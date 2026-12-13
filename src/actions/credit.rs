//! Ritiri, rimborsi e credito (analisi M5, M6). Un ritiro annulla le rate che scadono dopo la data
//! di efficacia, con una rettifica esplicita che tiene in pari i totali: quelle ancora da pagare
//! spariscono, quelle già pagate delle voci rimborsabili liberano il loro importo sull'incasso.
//! L'importo libero si rimborsa (contanti, bonifico) o diventa credito della persona che ha pagato,
//! usabile come metodo di pagamento.

use crate::sql::Fetch as _;
use chrono::{Datelike, NaiveDate};
use serde_json::Value;
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::model::{create, update};

use crate::error::AppError;
use crate::models;

#[derive(sqlx::FromRow)]
struct Future {
    id: Uuid,
    charge_id: Uuid,
    amount_cents: i64,
    paid_cents: i64,
    refundable: bool,
}

/// Annulla una rata col motivo e toglie le sue ripartizioni: l'incassato torna libero.
async fn cancel_installment(id: Uuid, reason: &str, release: bool) -> laravel::Result<()> {
    update!(models::Installment::query().filter(models::Installment::id.eq(id)) {
        cancelled_at: laravel::now().timestamp(),
        cancel_reason: reason,
    })
    .await?;
    if release {
        db::table("payment_allocation")
            .filter(col("installment_id").eq(id))
            .delete()
            .await?;
    }
    Ok(())
}

/// La rettifica che toglie dall'addebito le rate annullate, a nome dell'account della richiesta.
async fn adjust(charge: Uuid, kind: &str, amount: i64, reason: &str) -> laravel::Result<()> {
    db::table("charge_adjustment")
        .insert(values! {
            charge_id: charge,
            kind: kind,
            amount_cents: amount,
            reason: reason,
            created_by_account_id: db::raw!("nullif(current_setting('app.account_id', true), '')::uuid"),
        })
        .await?;
    Ok(())
}

/// Annulla le rate dell'iscrizione che scadono dopo `effective_on`. Restituisce l'importo già
/// pagato che torna libero sugli incassi (da rimborsare o mettere a credito).
pub(crate) async fn withdraw_charges(
    enrollment: Uuid,
    effective_on: NaiveDate,
    reason: &str,
) -> Result<i64, AppError> {
    // SQL: lucchetto sulle rate (`for update of i`) con l'incassato e la voce di listino
    let future: Vec<Future> = crate::sql::query(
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
    .bind(effective_on).all()
    .await?;
    let mut released = 0;
    let mut by_charge: Vec<(Uuid, i64)> = vec![];
    // una voce non rimborsabile già pagata resta com'è
    for f in future.iter().filter(|f| f.paid_cents == 0 || f.refundable) {
        cancel_installment(f.id, reason, f.paid_cents > 0).await?;
        if f.paid_cents > 0 {
            released += f.paid_cents;
        }
        match by_charge.last_mut() {
            Some((c, total)) if *c == f.charge_id => *total += f.amount_cents,
            _ => by_charge.push((f.charge_id, f.amount_cents)),
        }
    }
    for (charge, cancelled) in by_charge {
        adjust(charge, "withdrawal", -cancelled, reason).await?;
    }
    Ok(released)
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
        Some(r) => match r.get("percent").and_then(crate::support::money::decimal) {
            Some(p) => crate::support::money::percent_of(base.max(0), &p),
            None => r.get("amount_cents").and_then(Value::as_i64).unwrap_or(0),
        },
        None => 0,
    };
    Some((base - retention).max(0))
}

/// Annulla un addebito con una rettifica: le rate da pagare spariscono, quelle pagate liberano il
/// loro importo sugli incassi. Restituisce (importo tolto, importo liberato).
pub(crate) async fn cancel_charge(
    charge: Uuid,
    kind: &str,
    reason: &str,
) -> Result<(i64, i64), AppError> {
    // SQL: lucchetto sulle rate (`for update of i`) con l'incassato di ciascuna
    let rates: Vec<(Uuid, i64, i64)> = crate::sql::query(
        "select i.id, i.amount_cents,
                coalesce((select sum(pa.amount_cents) from payment_allocation pa
                          join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                          where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint
         from installment i where i.charge_id = $1 and i.cancelled_at is null
         for update of i",
    )
    .bind(charge).all()
    .await?;
    let (mut removed, mut released) = (0, 0);
    for (id, amount, paid) in rates {
        cancel_installment(id, reason, true).await?;
        removed += amount;
        released += paid;
    }
    if removed > 0 {
        adjust(charge, kind, -removed, reason).await?;
    }
    Ok((removed, released))
}

/// Conto di credito della persona verso l'entità, creato al primo uso e bloccato per il movimento.
pub(crate) async fn account(person: Uuid, entity: Uuid) -> Result<(Uuid, i64), AppError> {
    // SQL: upsert che restituisce l'id anche della riga che c'era già
    let id: Uuid = crate::sql::query(
        "insert into prepaid_account (person_id, legal_entity_id) values ($1, $2)
         on conflict (tenant_id, person_id, legal_entity_id) do update set scope = prepaid_account.scope
         returning id",
    )
    .bind(person)
    .bind(entity).scalar_one()
    .await?;
    // il lucchetto sulla riga mette in fila gli usi: il saldo non scende mai sotto zero
    lock_account(id).await?;
    Ok((id, balance(id).await?))
}

async fn lock_account(id: Uuid) -> laravel::Result<()> {
    models::PrepaidAccount::query()
        .filter(models::PrepaidAccount::id.eq(id))
        .lock_for_update()
        .first()
        .await?;
    Ok(())
}

/// Il saldo del conto di credito: la somma dei movimenti.
async fn balance(id: Uuid) -> laravel::Result<i64> {
    Ok(db::table("prepaid_entry")
        .filter(col("prepaid_account_id").eq(id))
        .sum("amount_cents")
        .await?
        .unwrap_or(0))
}

/// La ricevuta dell'incasso e quanto ne resta da stornare.
pub(crate) async fn receipt_left(payment: Uuid) -> Result<Option<(Uuid, i64)>, AppError> {
    // SQL: la ricevuta in vigore (non riemessa) col totale meno le note di credito
    Ok(crate::sql::query(
        "select d.id, (d.total_cents + coalesce((select sum(n.total_cents) from fiscal_document n
                                                 where n.related_document_id = d.id and n.kind = 'credit_note'), 0))::bigint
         from fiscal_document d where d.payment_id = $1 and d.kind in ('receipt', 'donation_receipt') and not exists (select 1 from fiscal_document r where r.tenant_id = d.tenant_id and r.related_document_id = d.id and r.kind = 'receipt')",
    )
    .bind(payment).optional()
    .await?)
}

/// Il credito scaduto decade (worker): si usa dal carico che scade prima, quindi quanto dei carichi
/// scaduti supera gli usi (e le scadenze) già fatti è il credito da togliere.
/// shortcut: vale se i carichi scadono nell'ordine in cui arrivano (stessa validità); se l'entità
/// cambia i mesi di validità servirebbe il conto per carico.
pub async fn expire() -> Result<i64, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let mut expired = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            // SQL: somme con `filter` per conto e la data di oggi nel fuso dell'ente
            let due: Vec<(Uuid, i64)> = crate::sql::query(
                "select prepaid_account_id,
                        (sum(amount_cents) filter (where amount_cents > 0
                                                    and expires_on < (now() at time zone 'Europe/Rome')::date)
                         + sum(amount_cents) filter (where amount_cents < 0))::bigint
                 from prepaid_entry group by prepaid_account_id
                 having sum(amount_cents) filter (where amount_cents > 0
                                                   and expires_on < (now() at time zone 'Europe/Rome')::date)
                        + coalesce(sum(amount_cents) filter (where amount_cents < 0), 0) > 0",
            ).all()
            .await?;
            for (account, _) in due {
                // ricalcolato sotto il lucchetto del conto, come gli usi
                lock_account(account).await?;
                // SQL: come sopra, per un conto solo
                let left: i64 = crate::sql::query(
                    "select greatest(coalesce(sum(amount_cents) filter (where amount_cents > 0
                                             and expires_on < (now() at time zone 'Europe/Rome')::date), 0)
                                     + coalesce(sum(amount_cents) filter (where amount_cents < 0), 0), 0)::bigint
                     from prepaid_entry where prepaid_account_id = $1",
                )
                .bind(account).scalar_one()
                .await?;
                if left > 0 {
                    create!(models::PrepaidEntry {
                        prepaid_account_id: account,
                        amount_cents: -left,
                        origin: "expiry",
                        note: "Credito scaduto",
                    })
                    .await?;
                    expired += left;
                }
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "credito scaduto", one);
    }
    Ok(expired)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
