//! Scadenzario delle rate (analisi M6): promemoria prima della scadenza e solleciti dopo, secondo
//! la politica dei solleciti (`dunning_policy`) dell'offerta, del tipo di offerta o dell'entità.
//! Un incasso chiude la rata e ferma gli avvisi. Promemoria e solleciti sono avvisi di servizio.
//! Se il worker salta dei giorni parte solo la soglia più recente, una volta sola. Oltre
//! `escalate_after_days` la rata va, una volta, nell'elenco per il responsabile della sezione; oltre
//! `late_fee.after_days` nasce, una volta, l'addebito della mora.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::levels::{self, Level, Origin};
use crate::messages::{NewEmail, enqueue_email};
use crate::permissions::{OFFER_MANAGE, PERSON_READ, STRUCTURE_MANAGE};
use crate::tenancy::begin;

/// Giorni di una lista `[ { <campo>: n } ]` della politica, in ordine.
fn days(policy: &Value, list: &str, field: &str) -> Vec<i64> {
    let mut out: Vec<i64> = policy
        .get(list)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| r.get(field).and_then(Value::as_i64))
        .collect();
    out.sort_unstable();
    out
}

/// Politica valida: promemoria a 0 o più giorni prima, solleciti da 1 giorno dopo.
pub fn check(policy: &Value) -> Result<(), String> {
    if policy.is_null() {
        return Ok(());
    }
    let list_ok = |list: &str, field: &str, min: i64| {
        policy.get(list).is_none_or(|l| {
            l.as_array().is_some_and(|a| {
                a.iter().all(|r| {
                    r.get(field)
                        .and_then(Value::as_i64)
                        .is_some_and(|d| (min..=365).contains(&d))
                })
            })
        })
    };
    if !list_ok("reminders", "days_before", 0) || !list_ok("notices", "days_after", 1) {
        return Err("promemoria da 0 a 365 giorni prima, solleciti da 1 a 365 giorni dopo".into());
    }
    if policy
        .get("escalate_after_days")
        .is_some_and(|d| !d.is_null() && d.as_i64().is_none_or(|d| d < 1))
    {
        return Err("elenco al responsabile dopo almeno un giorno".into());
    }
    if let Some(fee) = policy.get("late_fee").filter(|f| !f.is_null()) {
        let after = fee.get("after_days").and_then(Value::as_i64);
        let amount = fee.get("amount_cents").and_then(Value::as_i64);
        let percent = fee.get("percent").and_then(Value::as_f64);
        let size_ok = match (amount, percent) {
            (Some(a), None) => (1..=100_000).contains(&a),
            (None, Some(p)) => p > 0.0 && p <= 100.0,
            _ => false,
        };
        if !after.is_some_and(|d| (1..=365).contains(&d)) || !size_ok {
            return Err(
                "mora: da 1 a 365 giorni dopo, un importo fino a 1000 € o una percentuale".into(),
            );
        }
    }
    Ok(())
}

/// La mora della politica su quanto resta della rata: (giorni dopo la scadenza, importo).
fn late_fee(policy: &Value, left: i64) -> Option<(i64, i64)> {
    let fee = policy.get("late_fee")?;
    let amount = match fee.get("percent").and_then(Value::as_f64) {
        Some(p) => (left as f64 * p / 100.0).round() as i64,
        None => fee.get("amount_cents")?.as_i64()?,
    };
    Some((fee.get("after_days")?.as_i64()?, amount))
}

/// L'avviso da mandare oggi per una rata, se c'è: (tipo, soglia). `sent` sono gli avvisi già
/// partiti per la rata.
pub fn due_notice(
    policy: &Value,
    due: NaiveDate,
    today: NaiveDate,
    sent: &[(String, i64)],
) -> Option<(&'static str, i64)> {
    let late = (today - due).num_days();
    if late > 0 {
        // la soglia più alta già raggiunta, se non è partita lei o una più alta
        let d = *days(policy, "notices", "days_after")
            .iter()
            .filter(|d| **d <= late)
            .max()?;
        let done = sent.iter().any(|(k, s)| k == "notice" && *s >= d);
        (!done).then_some(("notice", d))
    } else {
        let left = -late;
        let d = *days(policy, "reminders", "days_before")
            .iter()
            .filter(|d| **d >= left)
            .min()?;
        let done = sent.iter().any(|(k, s)| k == "reminder" && *s <= d);
        (!done).then_some(("reminder", d))
    }
}

#[derive(sqlx::FromRow)]
struct Open {
    id: Uuid,
    charge_id: Uuid,
    /// La rata è la mora di un'altra rata.
    is_late_fee: bool,
    section_id: Option<Uuid>,
    section_name: Option<String>,
    due_date: NaiveDate,
    left_cents: i64,
    person_id: Uuid,
    person_name: String,
    description: String,
    entity_policy: Option<Value>,
    type_policy: Option<Value>,
    offer_policy: Option<Value>,
}

pub(crate) const OPEN: &str = "select i.id, c.id as charge_id, i.late_fee_for_installment_id is not null as is_late_fee, c.section_id, coalesce(s.name_i18n ->> 'it', s.code) as section_name, i.due_date,
        i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                   join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                   where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint as left_cents,
        c.person_id, pe.first_name || ' ' || pe.last_name as person_name, c.description,
        e.dunning_policy as entity_policy, t.dunning_policy as type_policy, o.dunning_policy as offer_policy
     from installment i
     join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
     join person pe on pe.tenant_id = c.tenant_id and pe.id = c.person_id
     join legal_entity e on e.tenant_id = c.tenant_id and e.id = c.legal_entity_id
     left join section s on s.tenant_id = c.tenant_id and s.id = c.section_id
     left join enrollment en on en.tenant_id = c.tenant_id and en.id = c.enrollment_id
     left join offer o on o.tenant_id = en.tenant_id and o.id = en.offer_id
     left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
     where i.cancelled_at is null and c.cancelled_at is null";

fn policy_of(o: &Open) -> Value {
    let at = |level| Origin {
        level,
        id: None,
        name: String::new(),
    };
    levels::resolve([
        (at(Level::LegalEntity), o.entity_policy.clone()),
        (at(Level::OfferType), o.type_policy.clone()),
        (at(Level::Offer), o.offer_policy.clone()),
    ])
    .value
}

/// Manda promemoria e solleciti del giorno, ente per ente. Restituisce quanti avvisi sono partiti.
pub async fn send_notices(pool: &PgPool) -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = sqlx::query_as(
        "select id, name, default_locale from platform.tenant where status = 'active'",
    )
    .fetch_all(pool)
    .await?;
    let mut sent_count = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = async {
            let mut tx = begin(pool, tenant).await?;
            let today = crate::tenancy::today(&mut tx).await?;
            // solo le rate con un residuo, e gli avvisi già partiti in una lettura sola: le rate
            // pagate di tutti gli anni non passano più da qui una per una
            let open: Vec<Open> = sqlx::query_as(&format!(
                "select * from ({OPEN}) x where x.left_cents > 0 order by x.due_date"
            ))
            .fetch_all(&mut *tx)
            .await?;
            let ids: Vec<Uuid> = open.iter().map(|o| o.id).collect();
            let logged: Vec<(Uuid, String, i64)> = sqlx::query_as(
                "select installment_id, kind, days::bigint from dunning_log where installment_id = any($1)",
            )
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await?;
            let mut sent_of: std::collections::HashMap<Uuid, Vec<(String, i64)>> = Default::default();
            for (installment, kind, days) in logged {
                sent_of.entry(installment).or_default().push((kind, days));
            }
            let mut escalated = vec![];
            for o in &open {
                let policy = policy_of(o);
                if policy.is_null() {
                    continue;
                }
                let sent = sent_of.remove(&o.id).unwrap_or_default();
                let late = (today - o.due_date).num_days();
                if let Some((after, amount)) = late_fee(&policy, o.left_cents)
                    && late >= after
                    && amount > 0
                    && !o.is_late_fee
                    && !sent.iter().any(|(k, _)| k == "late_fee")
                {
                    charge_late_fee(&mut tx, o, after, amount).await?;
                }
                if let Some(after) = policy.get("escalate_after_days").and_then(Value::as_i64)
                    && late >= after
                    && !sent.iter().any(|(k, _)| k == "escalation")
                {
                    log(&mut tx, o.id, "escalation", after).await?;
                    escalated.push(o);
                }
                let Some((kind, d)) = due_notice(&policy, o.due_date, today, &sent) else {
                    continue;
                };
                // la mora nasce già dovuta, accanto a un sollecito: niente promemoria, solo solleciti
                if kind == "reminder" && o.is_late_fee {
                    continue;
                }
                // a chi scrivere: i tutori che pagano per un minore, altrimenti la persona
                let recipients: Vec<(Uuid, String, String)> = sqlx::query_as(
                    "select g.id, g.email, g.first_name
                     from guardianship t join person g on g.tenant_id = t.tenant_id and g.id = t.guardian_id
                     join person p on p.tenant_id = t.tenant_id and p.id = t.ward_id
                     where t.ward_id = $1 and t.can_pay and g.email is not null
                       and t.valid_from <= current_date and (t.valid_to is null or t.valid_to >= current_date)
                       and p.birth_date > current_date - interval '18 years'
                     union
                     select p.id, p.email, p.first_name from person p
                     where p.id = $1 and p.email is not null
                       and (p.birth_date is null or p.birth_date <= current_date - interval '18 years')",
                )
                .bind(o.person_id)
                .fetch_all(&mut *tx)
                .await?;
                let template = if kind == "notice" {
                    "installment-overdue"
                } else {
                    "installment-due"
                };
                for (to, email, name) in recipients {
                    enqueue_email(
                        &mut tx,
                        NewEmail {
                            person_id: Some(to),
                            recipient: &email,
                            template,
                            locale: &locale,
                            payload: json!({"name": name, "person": o.person_name, "description": o.description,
                                            "amount": format!("{:.2}", o.left_cents as f64 / 100.0).replace('.', ","),
                                            "date": o.due_date.format("%d/%m/%Y").to_string(), "tenant": tenant_name}),
                        },
                    )
                    .await?;
                }
                log(&mut tx, o.id, kind, d).await?;
                sent_count += 1;
            }
            send_escalations(&mut tx, &escalated, &tenant_name, &locale).await?;
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "promemoria e solleciti delle rate", one);
    }
    Ok(sent_count)
}

async fn log(
    conn: &mut PgConnection,
    installment: Uuid,
    kind: &str,
    days: i64,
) -> Result<(), AppError> {
    sqlx::query("insert into dunning_log (installment_id, kind, days) values ($1, $2, $3)")
        .bind(installment)
        .bind(kind)
        .bind(days as i32)
        .execute(conn)
        .await?;
    Ok(())
}

/// L'addebito della mora: stessa entità, sezione, persona e natura della rata in ritardo, una rata
/// dovuta subito.
async fn charge_late_fee(
    conn: &mut PgConnection,
    o: &Open,
    after: i64,
    amount: i64,
) -> Result<(), AppError> {
    // rettifica e rata in più tengono somma delle rate = listino + rettifiche; la rata in ritardo resta com'è
    sqlx::query(
        "insert into charge_adjustment (charge_id, kind, amount_cents, reason)
         values ($1, 'late_fee', $2, 'Mora per ritardo')",
    )
    .bind(o.charge_id)
    .bind(amount)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "insert into installment (charge_id, seq, due_date, amount_cents, late_fee_for_installment_id)
         select $1, (coalesce(max(seq), 0) + 1)::smallint, current_date, $2, $3 from installment where charge_id = $1",
    )
    .bind(o.charge_id)
    .bind(amount)
    .bind(o.id)
    .execute(&mut *conn)
    .await?;
    log(conn, o.id, "late_fee", after).await
}

/// Un'email per responsabile con le rate da segnalare delle sue sezioni. Il responsabile di una
/// sezione è chi ci ha un ruolo con il permesso degli incassi; se non c'è, chi l'ha su tutto l'ente.
async fn send_escalations(
    conn: &mut PgConnection,
    escalated: &[&Open],
    tenant_name: &str,
    locale: &str,
) -> Result<(), AppError> {
    let mut lists: std::collections::BTreeMap<(Option<Uuid>, String), Vec<String>> =
        Default::default();
    for o in escalated {
        let managers: Vec<(Option<Uuid>, String)> = sqlx::query_as(
            "with holders as (
                 select a.person_id, a.email, ra.section_id
                 from role_assignment ra
                 join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
                 join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id
                 where current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to)
                   and ((r.is_system and r.key = 'admin')
                        or exists (select 1 from role_permission rp where rp.tenant_id = r.tenant_id
                                   and rp.role_id = r.id and rp.permission = 'payment.record'))
                   and (ra.section_id = $1 or num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0))
             select distinct person_id, email from holders
             where section_id = $1 or not exists (select 1 from holders where section_id = $1)",
        )
        .bind(o.section_id)
        .fetch_all(&mut *conn)
        .await?;
        let line = format!(
            "- {} · {} · {} € · scaduta il {} ({})",
            o.person_name,
            o.description,
            format!("{:.2}", o.left_cents as f64 / 100.0).replace('.', ","),
            o.due_date.format("%d/%m/%Y"),
            o.section_name.as_deref().unwrap_or("ente"),
        );
        for manager in managers {
            lists.entry(manager).or_default().push(line.clone());
        }
    }
    for ((person, email), lines) in lists {
        enqueue_email(
            conn,
            NewEmail {
                person_id: person,
                recipient: &email,
                template: "dunning-escalation",
                locale,
                payload: json!({"count": lines.len(), "list": lines.join("\n"), "tenant": tenant_name}),
            },
        )
        .await?;
    }
    Ok(())
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct DueQuery {
    /// Anche le rate che scadono entro questi giorni (predefinito 30).
    pub within_days: Option<i64>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct DueInstallment {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub description: String,
    pub due_date: NaiveDate,
    pub left_cents: i64,
    /// Giorni di ritardo (negativo = mancano ancora).
    pub days_late: i64,
    /// Oltre `escalate_after_days` della politica: da segnalare al responsabile.
    pub escalated: bool,
}

/// Rate da pagare: scadute e in scadenza, dalla più vecchia. Permesso `person.read`.
#[utoipa::path(get, path = "/installments/due", tag = "money", params(DueQuery), security(("session" = [])),
    responses((status = 200, body = Vec<DueInstallment>)))]
pub async fn due(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<DueQuery>,
) -> Result<Json<Vec<DueInstallment>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let open: Vec<Open> = sqlx::query_as(&format!(
        "{OPEN} and i.due_date <= current_date + make_interval(days => $1) order by i.due_date, person_name"
    ))
    .bind(q.within_days.unwrap_or(30) as i32)
    .fetch_all(&mut *tx)
    .await?;
    let today = crate::tenancy::today(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(
        open.into_iter()
            .filter(|o| o.left_cents > 0)
            .map(|o| {
                let late = (today - o.due_date).num_days();
                let escalate = policy_of(&o)
                    .get("escalate_after_days")
                    .and_then(Value::as_i64);
                DueInstallment {
                    escalated: escalate.is_some_and(|d| late >= d),
                    id: o.id,
                    person_id: o.person_id,
                    person_name: o.person_name,
                    description: o.description,
                    due_date: o.due_date,
                    left_cents: o.left_cents,
                    days_late: late,
                }
            })
            .collect(),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PolicyInput {
    /// `{ reminders: [{days_before}], notices: [{days_after}], escalate_after_days }`; null = eredita.
    #[schema(value_type = Object)]
    pub policy: Value,
}

/// Politica dei solleciti dell'entità giuridica. Permesso `person.read`.
#[utoipa::path(get, path = "/legal-entities/{id}/dunning-policy", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Object)))]
pub async fn entity_policy(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let policy: Option<Option<Value>> =
        sqlx::query_scalar("select dunning_policy from legal_entity where id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(Json(
        policy.ok_or(AppError::NotFound)?.unwrap_or(Value::Null),
    ))
}

async fn set(
    state: &AppState,
    current: &CurrentAccount,
    table: &'static str,
    permission: &'static str,
    id: Uuid,
    policy: &Value,
) -> Result<StatusCode, AppError> {
    check(policy).map_err(AppError::PriceInvalid)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, permission).await?;
    let done = sqlx::query(&format!(
        "update {table} set dunning_policy = $2 where id = $1"
    ))
    .bind(id)
    .bind(Some(policy).filter(|p| !p.is_null()))
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Imposta la politica dei solleciti dell'entità giuridica. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{id}/dunning-policy", tag = "money", params(("id" = Uuid, Path)),
    request_body = PolicyInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid`")))]
pub async fn set_entity(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(p): Json<PolicyInput>,
) -> Result<StatusCode, AppError> {
    set(
        &state,
        &current,
        "legal_entity",
        STRUCTURE_MANAGE,
        id,
        &p.policy,
    )
    .await
}

/// Politica dei solleciti dell'offerta (null = eredita). Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{id}/dunning-policy", tag = "money", params(("id" = Uuid, Path)),
    request_body = PolicyInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid`")))]
pub async fn set_offer(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(p): Json<PolicyInput>,
) -> Result<StatusCode, AppError> {
    set(&state, &current, "offer", OFFER_MANAGE, id, &p.policy).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn mora_a_importo_o_percentuale() {
        let fixed = json!({"late_fee": {"after_days": 7, "amount_cents": 500}});
        let percent = json!({"late_fee": {"after_days": 7, "percent": 10}});
        assert_eq!(late_fee(&fixed, 4000), Some((7, 500)));
        assert_eq!(late_fee(&percent, 4000), Some((7, 400)));
        assert!(check(&percent).is_ok());
        assert!(
            check(&json!({"late_fee": {"after_days": 7, "amount_cents": 500, "percent": 10}}))
                .is_err(),
            "o importo o percentuale"
        );
    }

    #[test]
    fn promemoria_e_solleciti_una_volta() {
        let policy = json!({"reminders": [{"days_before": 7}, {"days_before": 1}],
                            "notices": [{"days_after": 7}, {"days_after": 30}]});
        let due = d("2026-12-05");
        assert_eq!(
            due_notice(&policy, due, d("2026-11-20"), &[]),
            None,
            "troppo presto"
        );
        assert_eq!(
            due_notice(&policy, due, d("2026-11-28"), &[]),
            Some(("reminder", 7))
        );
        let sent = [("reminder".to_owned(), 7)];
        assert_eq!(
            due_notice(&policy, due, d("2026-11-29"), &sent),
            None,
            "già partito"
        );
        assert_eq!(
            due_notice(&policy, due, d("2026-12-04"), &sent),
            Some(("reminder", 1))
        );
        assert_eq!(
            due_notice(&policy, due, d("2026-12-08"), &[]),
            None,
            "il primo sollecito dopo 7 giorni"
        );
        assert_eq!(
            due_notice(&policy, due, d("2026-12-12"), &[]),
            Some(("notice", 7))
        );
        // il worker è rimasto fermo: parte solo il sollecito più recente
        assert_eq!(
            due_notice(&policy, due, d("2027-01-10"), &[]),
            Some(("notice", 30))
        );
        let sent = [("notice".to_owned(), 30)];
        assert_eq!(due_notice(&policy, due, d("2027-01-11"), &sent), None);
        assert!(check(&json!({"notices": [{"days_after": 0}]})).is_err());
        assert!(check(&policy).is_ok());
    }
}
