//! Ritiri, rimborsi e credito (analisi M5, M6). Un ritiro annulla le rate che scadono dopo la data
//! di efficacia, con una rettifica esplicita che tiene in pari i totali: quelle ancora da pagare
//! spariscono, quelle già pagate delle voci rimborsabili liberano il loro importo sull'incasso.
//! L'importo libero si rimborsa (contanti, bonifico) o diventa credito della persona che ha pagato,
//! usabile come metodo di pagamento.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, REFUND_APPROVE};

#[derive(sqlx::FromRow)]
struct Future {
    id: Uuid,
    charge_id: Uuid,
    amount_cents: i64,
    paid_cents: i64,
    refundable: bool,
}

/// Annulla le rate dell'iscrizione che scadono dopo `effective_on`. Restituisce l'importo già
/// pagato che torna libero sugli incassi (da rimborsare o mettere a credito).
pub(crate) async fn withdraw_charges(
    conn: &mut PgConnection,
    enrollment: Uuid,
    effective_on: NaiveDate,
    reason: &str,
) -> Result<i64, AppError> {
    let future: Vec<Future> = sqlx::query_as(
        "select i.id, i.charge_id, i.amount_cents,
                coalesce((select sum(pa.amount_cents) from payment_allocation pa
                          join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                          where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint as paid_cents,
                coalesce(op.refundable, true) as refundable
         from installment i
         join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         left join offer_price op on op.tenant_id = c.tenant_id and op.id = c.offer_price_id
         where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null and i.due_date > $2
         order by i.charge_id, i.seq
         for update of i",
    )
    .bind(enrollment)
    .bind(effective_on)
    .fetch_all(&mut *conn)
    .await?;
    let mut released = 0;
    let mut by_charge: Vec<(Uuid, i64)> = vec![];
    // una voce non rimborsabile già pagata resta com'è
    for f in future.iter().filter(|f| f.paid_cents == 0 || f.refundable) {
        sqlx::query(
            "update installment set cancelled_at = now(), cancel_reason = $2 where id = $1",
        )
        .bind(f.id)
        .bind(reason)
        .execute(&mut *conn)
        .await?;
        if f.paid_cents > 0 {
            sqlx::query("delete from payment_allocation where installment_id = $1")
                .bind(f.id)
                .execute(&mut *conn)
                .await?;
            released += f.paid_cents;
        }
        match by_charge.last_mut() {
            Some((c, total)) if *c == f.charge_id => *total += f.amount_cents,
            _ => by_charge.push((f.charge_id, f.amount_cents)),
        }
    }
    for (charge, cancelled) in by_charge {
        sqlx::query(
            "insert into charge_adjustment (charge_id, kind, amount_cents, reason, created_by_account_id)
             values ($1, 'withdrawal', $2, $3, nullif(current_setting('app.account_id', true), '')::uuid)",
        )
        .bind(charge)
        .bind(-cancelled)
        .bind(reason)
        .execute(&mut *conn)
        .await?;
    }
    Ok(released)
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct PreviewQuery {
    /// Data di efficacia del ritiro (predefinita oggi).
    pub effective_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct WithdrawalPreview {
    /// Già pagato sulle voci rimborsabili.
    pub paid_cents: i64,
    /// Quanto il ritiro libera sugli incassi: le rate pagate che scadono dopo la data.
    pub released_cents: i64,
    /// Rate ancora da pagare che il ritiro annulla.
    pub cancelled_cents: i64,
    /// Rimborso proposto dalla regola dell'offerta (o del tipo; predefinita il pro-rata per giorni),
    /// correggibile. Assente se la regola è pro-rata e l'offerta non ha inizio e fine.
    pub pro_rata_cents: Option<i64>,
    /// La regola usata: `none`, `pro_rata_time`.
    pub refund_mode: String,
}

/// Regola di rimborso valida: `mode` none o pro_rata_time (`unit` day o month), trattenuta
/// facoltativa a importo o percentuale.
pub fn check_refund_policy(policy: &Value) -> Result<(), String> {
    if policy.is_null() {
        return Ok(());
    }
    let mode_ok = matches!(
        policy.get("mode").and_then(Value::as_str),
        Some("none" | "pro_rata_time")
    );
    let unit_ok = policy
        .get("unit")
        .is_none_or(|u| matches!(u.as_str(), Some("day" | "month")));
    let retention_ok = policy.get("retention").is_none_or(|r| {
        match (
            r.get("amount_cents").and_then(Value::as_i64),
            r.get("percent").and_then(Value::as_f64),
        ) {
            (Some(a), None) => a >= 0,
            (None, Some(p)) => (0.0..=100.0).contains(&p),
            _ => false,
        }
    });
    if mode_ok && unit_ok && retention_ok {
        Ok(())
    } else {
        Err("regola di rimborso: modo none o pro_rata_time, unità day o month, trattenuta a importo o percentuale".into())
    }
}

/// Mesi di calendario toccati fra due date, estremi compresi.
fn months(from: NaiveDate, to: NaiveDate) -> i64 {
    i64::from(to.year() - from.year()) * 12 + i64::from(to.month()) - i64::from(from.month()) + 1
}

/// Rimborso proposto dalla regola: il pagato meno la quota goduta del periodo, meno la trattenuta.
pub fn proposal(
    policy: &Value,
    paid: i64,
    due: i64,
    period: Option<(NaiveDate, NaiveDate)>,
    on: NaiveDate,
) -> Option<i64> {
    let base = match policy.get("mode").and_then(Value::as_str) {
        Some("none") => return Some(0),
        _ => {
            let (s, e) = period.filter(|(s, e)| e > s)?;
            let (total, used) = if policy.get("unit").and_then(Value::as_str) == Some("month") {
                let total = months(s, e);
                (total, months(s, on.max(s)).clamp(0, total))
            } else {
                let total = (e - s).num_days();
                (total, (on - s).num_days().clamp(0, total))
            };
            paid - due * used / total
        }
    };
    let retention = match policy.get("retention") {
        Some(r) => match r.get("percent").and_then(Value::as_f64) {
            Some(p) => (base.max(0) as f64 * p / 100.0).round() as i64,
            None => r.get("amount_cents").and_then(Value::as_i64).unwrap_or(0),
        },
        None => 0,
    };
    Some((base - retention).max(0))
}

/// Proposta per un ritiro, senza farlo: cosa liberano le rate e quanto sarebbe il rimborso in
/// proporzione ai giorni non goduti. Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/{id}/withdrawal-preview", tag = "offers",
    params(("id" = Uuid, Path), PreviewQuery), security(("session" = [])),
    responses((status = 200, body = WithdrawalPreview), (status = 404, body = ErrorBody)))]
pub async fn withdrawal_preview(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Query(q): Query<PreviewQuery>,
) -> Result<Json<WithdrawalPreview>, AppError> {
    let on = q.effective_on.unwrap_or_else(crate::tenancy::today_offline);
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let (starts, ends, policy): (Option<NaiveDate>, Option<NaiveDate>, Option<Value>) =
        sqlx::query_as(
            "select o.starts_on, o.ends_on, coalesce(o.refund_policy, t.refund_policy)
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         where e.id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let (due, paid, released, cancelled): (i64, i64, i64, i64) = sqlx::query_as(
        "select coalesce(sum(amount_cents) filter (where refundable), 0)::bigint,
                coalesce(sum(paid) filter (where refundable), 0)::bigint,
                coalesce(sum(paid) filter (where refundable and due_date > $2), 0)::bigint,
                coalesce(sum(amount_cents - paid) filter (where due_date > $2 and (paid = 0 or refundable)), 0)::bigint
         from (select i.amount_cents, i.due_date, coalesce(op.refundable, true) as refundable,
                      coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0) as paid
               from installment i
               join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
               left join offer_price op on op.tenant_id = c.tenant_id and op.id = c.offer_price_id
               where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null) x",
    )
    .bind(id)
    .bind(on)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let policy = policy.unwrap_or_else(|| json!({"mode": "pro_rata_time", "unit": "day"}));
    Ok(Json(WithdrawalPreview {
        paid_cents: paid,
        released_cents: released,
        cancelled_cents: cancelled,
        pro_rata_cents: proposal(&policy, paid, due, starts.zip(ends), on),
        refund_mode: policy["mode"].as_str().unwrap_or("pro_rata_time").into(),
    }))
}

/// Annulla un addebito con una rettifica: le rate da pagare spariscono, quelle pagate liberano il
/// loro importo sugli incassi. Restituisce (importo tolto, importo liberato).
pub(crate) async fn cancel_charge(
    conn: &mut PgConnection,
    charge: Uuid,
    kind: &str,
    reason: &str,
) -> Result<(i64, i64), AppError> {
    let rates: Vec<(Uuid, i64, i64)> = sqlx::query_as(
        "select i.id, i.amount_cents,
                coalesce((select sum(pa.amount_cents) from payment_allocation pa
                          join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                          where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint
         from installment i where i.charge_id = $1 and i.cancelled_at is null
         for update of i",
    )
    .bind(charge)
    .fetch_all(&mut *conn)
    .await?;
    let (mut removed, mut released) = (0, 0);
    for (id, amount, paid) in rates {
        sqlx::query(
            "update installment set cancelled_at = now(), cancel_reason = $2 where id = $1",
        )
        .bind(id)
        .bind(reason)
        .execute(&mut *conn)
        .await?;
        sqlx::query("delete from payment_allocation where installment_id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await?;
        removed += amount;
        released += paid;
    }
    if removed > 0 {
        sqlx::query(
            "insert into charge_adjustment (charge_id, kind, amount_cents, reason, created_by_account_id)
             values ($1, $2, $3, $4, nullif(current_setting('app.account_id', true), '')::uuid)",
        )
        .bind(charge)
        .bind(kind)
        .bind(-removed)
        .bind(reason)
        .execute(&mut *conn)
        .await?;
    }
    Ok((removed, released))
}

/// Conto di credito della persona verso l'entità, creato al primo uso e bloccato per il movimento.
pub(crate) async fn account(
    conn: &mut PgConnection,
    person: Uuid,
    entity: Uuid,
) -> Result<(Uuid, i64), AppError> {
    let id: Uuid = sqlx::query_scalar(
        "insert into prepaid_account (person_id, legal_entity_id) values ($1, $2)
         on conflict (tenant_id, person_id, legal_entity_id) do update set scope = prepaid_account.scope
         returning id",
    )
    .bind(person)
    .bind(entity)
    .fetch_one(&mut *conn)
    .await?;
    // il lucchetto sulla riga mette in fila gli usi: il saldo non scende mai sotto zero
    sqlx::query("select 1 from prepaid_account where id = $1 for update")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    let balance: i64 = sqlx::query_scalar(
        "select coalesce(sum(amount_cents), 0)::bigint from prepaid_entry where prepaid_account_id = $1",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    Ok((id, balance))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Credit {
    pub legal_entity_id: Uuid,
    pub entity_name: String,
    pub balance_cents: i64,
}

/// Credito della persona, per entità. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}/credit", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Credit>)))]
pub async fn of_person(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<Credit>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select a.legal_entity_id, e.name as entity_name,
                coalesce((select sum(x.amount_cents) from prepaid_entry x where x.prepaid_account_id = a.id), 0)::bigint as balance_cents
         from prepaid_account a join legal_entity e on e.tenant_id = a.tenant_id and e.id = a.legal_entity_id
         where a.person_id = $1 order by e.name",
    )
    .bind(person)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RefundInput {
    pub amount_cents: i64,
    /// `cash`, `bank_transfer` o `credit` (credito a chi ha pagato).
    pub method: String,
    pub reason: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RefundSaved {
    pub id: Uuid,
    /// Nota di credito collegata alla ricevuta per il denaro restituito (non per il credito).
    pub credit_note: Option<crate::fiscal::CreditNote>,
}

/// Rimborsa la parte libera di un incasso (non ripartita su rate), o la mette a credito di chi ha
/// pagato. Il denaro restituito storna la ricevuta per lo stesso importo, con una nota di credito
/// collegata; il credito no, perché resta all'ente e paga altre rate. Permesso `refund.approve`.
#[utoipa::path(post, path = "/payments/{id}/refund", tag = "money", params(("id" = Uuid, Path)),
    request_body = RefundInput, security(("session" = [])),
    responses((status = 201, body = RefundSaved), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn refund(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(payment): Path<Uuid>,
    Json(r): Json<RefundInput>,
) -> Result<(StatusCode, Json<RefundSaved>), AppError> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    if !["cash", "bank_transfer", "credit"].contains(&r.method.as_str())
        || r.reason.trim().is_empty()
    {
        return Err(invalid("metodo e motivo del rimborso"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, REFUND_APPROVE).await?;
    let (entity, payer, method, available): (Uuid, Option<Uuid>, String, i64) = sqlx::query_as(
        "select p.legal_entity_id, p.payer_person_id, p.method,
                (p.amount_cents - coalesce((select sum(amount_cents) from payment_allocation where payment_id = p.id), 0)
                                - coalesce((select sum(amount_cents) from refund where payment_id = p.id), 0))::bigint
         from payment p where p.id = $1 and p.status = 'succeeded' for update",
    )
    .bind(payment)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if r.amount_cents <= 0 || r.amount_cents > available {
        return Err(invalid("importo oltre la parte libera dell'incasso"));
    }
    if method == "credit" && r.method != "credit" {
        return Err(invalid("un pagamento col credito torna solo a credito"));
    }
    let id: Uuid = sqlx::query_scalar(
        "insert into refund (payment_id, amount_cents, refunded_on, reason, created_by_account_id, method,
                             approved_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $5) returning id",
    )
    .bind(payment)
    .bind(r.amount_cents)
    .bind(crate::tenancy::today(&mut tx).await?)
    .bind(r.reason.trim())
    .bind(current.id)
    .bind(&r.method)
    .fetch_one(&mut *tx)
    .await?;
    if r.method == "credit" {
        let payer =
            payer.ok_or_else(|| invalid("incasso senza pagante: il credito va a una persona"))?;
        let (account, _) = account(&mut tx, payer, entity).await?;
        sqlx::query(
            "insert into prepaid_entry (prepaid_account_id, amount_cents, origin, refund_id, note)
             values ($1, $2, 'refund', $3, $4)",
        )
        .bind(account)
        .bind(r.amount_cents)
        .bind(id)
        .bind(r.reason.trim())
        .execute(&mut *tx)
        .await?;
    }
    let credit_note = match receipt_left(&mut tx, payment).await? {
        Some((receipt, left)) if r.method != "credit" && left > 0 => {
            let origin = crate::recovery::origin(&headers, state.secure_cookies);
            Some(
                crate::fiscal::issue_credit_note(
                    &mut tx,
                    &origin,
                    receipt,
                    Some(r.amount_cents.min(left)),
                    &format!("Rimborso: {}", r.reason.trim()),
                )
                .await?,
            )
        }
        _ => None,
    };
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(RefundSaved { id, credit_note })))
}

/// La ricevuta dell'incasso e quanto ne resta da stornare.
pub(crate) async fn receipt_left(
    conn: &mut PgConnection,
    payment: Uuid,
) -> Result<Option<(Uuid, i64)>, AppError> {
    Ok(sqlx::query_as(
        "select d.id, (d.total_cents + coalesce((select sum(n.total_cents) from fiscal_document n
                                                 where n.related_document_id = d.id and n.kind = 'credit_note'), 0))::bigint
         from fiscal_document d where d.payment_id = $1 and d.kind in ('receipt', 'donation_receipt') and not exists (select 1 from fiscal_document r where r.tenant_id = d.tenant_id and r.related_document_id = d.id and r.kind = 'receipt')",
    )
    .bind(payment)
    .fetch_optional(conn)
    .await?)
}

/// Il credito scaduto decade (worker): si usa dal carico che scade prima, quindi quanto dei carichi
/// scaduti supera gli usi (e le scadenze) già fatti è il credito da togliere.
/// shortcut: vale se i carichi scadono nell'ordine in cui arrivano (stessa validità); se l'entità
/// cambia i mesi di validità servirebbe il conto per carico.
pub async fn expire(pool: &sqlx::PgPool) -> Result<i64, AppError> {
    let tenants: Vec<Uuid> =
        sqlx::query_scalar("select id from platform.tenant where status = 'active'")
            .fetch_all(pool)
            .await?;
    let mut expired = 0;
    for tenant in tenants {
        let one = async {
            let mut tx = crate::tenancy::begin(pool, tenant).await?;
            let due: Vec<(Uuid, i64)> = sqlx::query_as(
                "select prepaid_account_id,
                        (sum(amount_cents) filter (where amount_cents > 0
                                                    and expires_on < (now() at time zone 'Europe/Rome')::date)
                         + sum(amount_cents) filter (where amount_cents < 0))::bigint
                 from prepaid_entry group by prepaid_account_id
                 having sum(amount_cents) filter (where amount_cents > 0
                                                   and expires_on < (now() at time zone 'Europe/Rome')::date)
                        + coalesce(sum(amount_cents) filter (where amount_cents < 0), 0) > 0",
            )
            .fetch_all(&mut *tx)
            .await?;
            for (account, _) in due {
                // ricalcolato sotto il lucchetto del conto, come gli usi
                sqlx::query("select 1 from prepaid_account where id = $1 for update")
                    .bind(account)
                    .execute(&mut *tx)
                    .await?;
                let left: i64 = sqlx::query_scalar(
                    "select greatest(coalesce(sum(amount_cents) filter (where amount_cents > 0
                                             and expires_on < (now() at time zone 'Europe/Rome')::date), 0)
                                     + coalesce(sum(amount_cents) filter (where amount_cents < 0), 0), 0)::bigint
                     from prepaid_entry where prepaid_account_id = $1",
                )
                .bind(account)
                .fetch_one(&mut *tx)
                .await?;
                if left > 0 {
                    sqlx::query(
                        "insert into prepaid_entry (prepaid_account_id, amount_cents, origin, note)
                         values ($1, $2, 'expiry', 'Credito scaduto')",
                    )
                    .bind(account)
                    .bind(-left)
                    .execute(&mut *tx)
                    .await?;
                    expired += left;
                }
            }
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "credito scaduto", one);
    }
    Ok(expired)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn proposta_di_rimborso() {
        let period = Some((d("2026-09-01"), d("2027-06-30")));
        let day = json!({"mode": "pro_rata_time", "unit": "day"});
        // pagato tutto (900), goduti 136 giorni su 302
        assert_eq!(
            proposal(&day, 900, 900, period, d("2027-01-15")),
            Some(900 - 900 * 136 / 302)
        );
        // a mesi: settembre-gennaio sono 5 su 10
        let month = json!({"mode": "pro_rata_time", "unit": "month"});
        assert_eq!(
            proposal(&month, 900, 900, period, d("2027-01-15")),
            Some(450)
        );
        // trattenuta del 10% sulla proposta
        let kept = json!({"mode": "pro_rata_time", "unit": "month", "retention": {"percent": 10}});
        assert_eq!(
            proposal(&kept, 900, 900, period, d("2027-01-15")),
            Some(405)
        );
        assert_eq!(
            proposal(&json!({"mode": "none"}), 900, 900, period, d("2027-01-15")),
            Some(0)
        );
        assert_eq!(
            proposal(&day, 900, 900, None, d("2027-01-15")),
            None,
            "senza date niente pro-rata"
        );
        assert!(check_refund_policy(&kept).is_ok());
        assert!(check_refund_policy(&json!({"mode": "always"})).is_err());
    }
}
