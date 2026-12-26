//! Scadenzario delle rate (analisi M6): promemoria prima della scadenza e solleciti dopo, secondo
//! la politica dei solleciti (`dunning_policy`) dell'offerta, del tipo di offerta o dell'entità.
//! Un incasso chiude la rata e ferma gli avvisi. Promemoria e solleciti sono avvisi di servizio.
//! Se il worker salta dei giorni parte solo la soglia più recente, una volta sola. Oltre
//! `escalate_after_days` la rata va, una volta, nell'elenco per il responsabile della sezione; oltre
//! `late_fee.after_days` nasce, una volta, l'addebito della mora.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::model::create;

use crate::error::AppError;
use crate::levels::{self, Level, Origin};
use crate::messages::{NewEmail, enqueue_email};
use crate::models;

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
                a.len() <= 50
                    && a.iter().all(|r| {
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
    let amount = match fee.get("percent").and_then(crate::support::money::decimal) {
        Some(p) => crate::support::money::percent_of(left, &p),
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
pub(crate) struct Open {
    pub(crate) id: Uuid,
    pub(crate) charge_id: Uuid,
    pub(crate) legal_entity_id: Uuid,
    /// La rata è la mora di un'altra rata.
    pub(crate) is_late_fee: bool,
    pub(crate) section_id: Option<Uuid>,
    pub(crate) section_name: Option<String>,
    pub(crate) due_date: NaiveDate,
    pub(crate) left_cents: i64,
    pub(crate) person_id: Uuid,
    pub(crate) person_name: String,
    pub(crate) description: String,
    pub(crate) entity_policy: Option<Value>,
    pub(crate) type_policy: Option<Value>,
    pub(crate) offer_policy: Option<Value>,
}

pub(crate) const OPEN: &str = "select i.id, c.id as charge_id, c.legal_entity_id, i.late_fee_for_installment_id is not null as is_late_fee, c.section_id, coalesce(s.name_i18n ->> 'it', s.code) as section_name, i.due_date,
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

pub(crate) fn policy_of(o: &Open) -> Value {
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

/// Le rate aperte con un residuo, dalla più vecchia.
pub(crate) async fn with_balance() -> laravel::Result<Vec<Open>> {
    // SQL: rate aperte col residuo e le politiche di entità, tipo e offerta (sette join)
    crate::sql::query_built(&format!(
        "select * from ({OPEN}) x where x.left_cents > 0 order by x.due_date"
    ))
    .all()
    .await
}

/// Gli avvisi già partiti, (tipo, giorni) per rata.
pub(crate) type Sent = std::collections::HashMap<Uuid, Vec<(String, i64)>>;

/// Gli avvisi già partiti delle rate, in una lettura sola.
pub(crate) async fn already_sent(open: &[Open]) -> laravel::Result<Sent> {
    let ids: Vec<Uuid> = open.iter().map(|o| o.id).collect();
    let logged: Vec<(Uuid, String, i64)> = db::table("dunning_log")
        .select(["installment_id", "kind", "days"])
        .filter(col("installment_id").is_in(&ids))
        .get()
        .await?;
    let mut sent = Sent::new();
    for (installment, kind, days) in logged {
        sent.entry(installment).or_default().push((kind, days));
    }
    Ok(sent)
}

/// Manda promemoria e solleciti del giorno, ente per ente. Restituisce quanti avvisi sono partiti.
pub async fn send_notices() -> Result<usize, AppError> {
    send_notices_for(None).await
}

/// Lo scheduler considera tutti gli enti attivi, le prove solo il proprio.
pub async fn send_notices_for(only: Option<Uuid>) -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = db::table("platform.tenant")
        .select(["id", "name", "default_locale"])
        .filter(col("status").eq("active"))
        .filter(only.map(|id| col("id").eq(id)))
        .get()
        .await?;
    let mut sent_count = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = crate::tenancy::run(tenant, async || {
            let today = crate::tenancy::today().await?;
            let open = with_balance().await?;
            let mut sent_of = already_sent(&open).await?;
            let recipients = recipients(open.iter().map(|o| o.person_id).collect()).await?;
            let mut escalated = vec![];
            // gli avvisi del giro, poi un'email per destinatario
            let mut due = vec![];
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
                    charge_late_fee(o, after, amount).await?;
                }
                if let Some(after) = policy.get("escalate_after_days").and_then(Value::as_i64)
                    && late >= after
                    && !sent.iter().any(|(k, _)| k == "escalation")
                {
                    log(o.id, "escalation", after).await?;
                    escalated.push(o);
                }
                let Some((kind, d)) = due_notice(&policy, o.due_date, today, &sent) else {
                    continue;
                };
                // la mora nasce già dovuta, accanto a un sollecito: niente promemoria, solo solleciti
                if kind == "reminder" && o.is_late_fee {
                    continue;
                }
                due.push(o);
                log(o.id, kind, d).await?;
                sent_count += 1;
            }
            send_grouped(&due, &recipients, &tenant_name, &locale).await?;
            send_escalations(&escalated, &tenant_name, &locale).await?;
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "promemoria e solleciti delle rate", one);
    }
    Ok(sent_count)
}

/// A chi scrivere: persona, email, nome.
pub(crate) type Recipients = Vec<(Uuid, String, String)>;

/// Righe (di chi si tratta, a chi scrivere, email, nome) raccolte per persona.
pub(crate) fn by_person(
    rows: Vec<(Uuid, Uuid, String, String)>,
) -> std::collections::HashMap<Uuid, Recipients> {
    let mut out: std::collections::HashMap<Uuid, Recipients> = Default::default();
    for (about, to, email, name) in rows {
        out.entry(about).or_default().push((to, email, name));
    }
    out
}

/// A chi scrivere delle rate di queste persone: i tutori che pagano per un minore, altrimenti la
/// persona. Chi non ha nessuno con un'email manca.
pub(crate) async fn recipients(
    people: Vec<Uuid>,
) -> laravel::Result<std::collections::HashMap<Uuid, Recipients>> {
    // SQL: `union` di tutori e persona, con l'età dalla data di oggi del database
    let rows = crate::sql::query(
        "select t.ward_id, g.id, g.email, g.first_name
         from guardianship t join person g on g.tenant_id = t.tenant_id and g.id = t.guardian_id
         join person p on p.tenant_id = t.tenant_id and p.id = t.ward_id
         where t.ward_id = any($1) and t.can_pay and g.email is not null and g.deleted_at is null and p.deleted_at is null
           and t.valid_from <= (now() at time zone 'Europe/Rome')::date and (t.valid_to is null or t.valid_to >= (now() at time zone 'Europe/Rome')::date)
           and p.birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years'
         union
         select p.id, p.id, p.email, p.first_name from person p
         where p.id = any($1) and p.email is not null and p.deleted_at is null
           and (p.birth_date is null or p.birth_date <= (now() at time zone 'Europe/Rome')::date - interval '18 years')
         order by 1, 2",
    )
    .bind(people)
    .all()
    .await?;
    Ok(by_person(rows))
}

async fn log(installment: Uuid, kind: &str, days: i64) -> Result<(), AppError> {
    db::table("dunning_log")
        .insert(values! { installment_id: installment, kind: kind, days: days as i32 })
        .await?;
    Ok(())
}

/// L'addebito della mora: stessa entità, sezione, persona e natura della rata in ritardo, una rata
/// dovuta subito.
async fn charge_late_fee(o: &Open, after: i64, amount: i64) -> Result<(), AppError> {
    // rettifica e rata in più tengono somma delle rate = listino + rettifiche; la rata in ritardo resta com'è
    create!(models::ChargeAdjustment {
        charge_id: o.charge_id,
        kind: "late_fee",
        amount_cents: amount,
        reason: "Mora per ritardo",
    })
    .await?;
    // SQL: `insert … select` col numero di rata successivo, in una sola istruzione
    crate::sql::query(
        "insert into installment (charge_id, seq, due_date, amount_cents, late_fee_for_installment_id)
         select $1, (coalesce(max(seq), 0) + 1)::smallint, (now() at time zone 'Europe/Rome')::date, $2, $3 from installment where charge_id = $1",
    )
    .bind(o.charge_id)
    .bind(amount)
    .bind(o.id).exec()
    .await?;
    log(o.id, "late_fee", after).await
}

/// Un'email per responsabile con le rate da segnalare delle sue sezioni. Il responsabile di una
/// sezione è chi ci ha un ruolo con il permesso degli incassi; se non c'è, chi l'ha su tutto l'ente.
async fn send_escalations(
    escalated: &[&Open],
    tenant_name: &str,
    locale: &str,
) -> Result<(), AppError> {
    let mut lists: std::collections::BTreeMap<(Option<Uuid>, String), Vec<String>> =
        Default::default();
    for o in escalated {
        // SQL: CTE di chi ha il permesso degli incassi sulla sezione o su tutto l'ente
        let managers: Vec<(Option<Uuid>, String)> = crate::sql::query(
            "with holders as (
                 select a.person_id, a.email, ra.section_id
                 from role_assignment ra
                 join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
                 join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id
                 where (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
                   and ((r.is_system and r.key = 'admin')
                        or exists (select 1 from role_permission rp where rp.tenant_id = r.tenant_id
                                   and rp.role_id = r.id and rp.permission = 'payment.record'))
                   and (ra.section_id = $1 or num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0))
             select distinct person_id, email from holders
             where section_id = $1 or not exists (select 1 from holders where section_id = $1)",
        )
        .bind(o.section_id).all()
        .await?;
        let line = format!(
            "- {} · {} · {} € · scaduta il {} ({})",
            o.person_name,
            o.description,
            crate::support::money::euros_it(o.left_cents),
            o.due_date.format("%d/%m/%Y"),
            o.section_name.as_deref().unwrap_or("ente"),
        );
        for manager in managers {
            lists.entry(manager).or_default().push(line.clone());
        }
    }
    for ((person, email), lines) in lists {
        enqueue_email(NewEmail {
            source: None,
            person_id: person,
            recipient: &email,
            template: "dunning-escalation",
            locale,
            payload: json!({"count": lines.len(), "list": lines.join("\n"), "tenant": tenant_name}),
        })
        .await?;
    }
    Ok(())
}

/// La rata aperta, col residuo e la persona; `None` se annullata o sconosciuta.
pub(crate) async fn open_installment(id: Uuid) -> laravel::Result<Option<Open>> {
    // SQL: la stessa lettura di `with_balance`, per una rata
    crate::sql::query_built(&format!("{OPEN} and i.id = $1"))
        .bind(id)
        .optional()
        .await
}

/// Le rate da avvisare insieme e a chi scriverne.
pub(crate) struct Plan {
    pub(crate) opens: Vec<Open>,
    pub(crate) recipients: std::collections::HashMap<Uuid, Recipients>,
}

impl Plan {
    /// Le email che partiranno: una per destinatario.
    pub(crate) fn emails(&self) -> usize {
        groups(&self.opens.iter().collect::<Vec<_>>(), &self.recipients).len()
    }
}

/// Un destinatario con le rate di cui gli si scrive, delle persone che segue, in ordine di nome.
type Group<'a> = ((Uuid, String), (String, Vec<&'a Open>));

/// Le rate raggruppate per destinatario: chi segue più persone (due figli) riceve una sola email;
/// una persona con due tutori che pagano dà un'email a ciascuno.
fn groups<'a>(
    opens: &[&'a Open],
    recipients: &std::collections::HashMap<Uuid, Recipients>,
) -> Vec<Group<'a>> {
    let mut out: std::collections::BTreeMap<(Uuid, String), (String, Vec<&'a Open>)> =
        Default::default();
    for o in opens {
        for (to, email, name) in recipients.get(&o.person_id).into_iter().flatten() {
            out.entry((*to, email.clone()))
                .or_insert_with(|| (name.clone(), vec![]))
                .1
                .push(o);
        }
    }
    for (_, list) in out.values_mut() {
        list.sort_by(|a, b| (&a.person_name, a.due_date).cmp(&(&b.person_name, b.due_date)));
    }
    out.into_iter().collect()
}

/// L'elenco del riepilogo: per ogni persona il suo totale e le sue rate, scadute o in scadenza.
fn summary_list(list: &[&Open], today: NaiveDate, locale: &str) -> String {
    let money = crate::support::money::euros_it;
    let mut out: Vec<String> = vec![];
    for chunk in list.chunk_by(|a, b| a.person_id == b.person_id) {
        let total: i64 = chunk.iter().map(|o| o.left_cents).sum();
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push(crate::i18n::t(
            locale,
            "installments-summary-person",
            &[("person", &chunk[0].person_name), ("total", &money(total))],
        ));
        for o in chunk {
            let id = if o.due_date < today {
                "installments-summary-overdue"
            } else {
                "installments-summary-due"
            };
            let date = o.due_date.format("%d/%m/%Y").to_string();
            out.push(crate::i18n::t(
                locale,
                id,
                &[
                    ("description", &o.description),
                    ("amount", &money(o.left_cents)),
                    ("date", &date),
                ],
            ));
        }
    }
    out.join("\n")
}

/// Le email degli avvisi di queste rate, una per destinatario. Con una rata sola resta l'avviso
/// della rata (promemoria se non è scaduta, sollecito se lo è); con più rate, anche di più
/// persone seguite dallo stesso destinatario, il riepilogo con le rate di ognuna e il totale.
pub(crate) async fn send_grouped(
    opens: &[&Open],
    recipients: &std::collections::HashMap<Uuid, Recipients>,
    tenant_name: &str,
    locale: &str,
) -> Result<(), AppError> {
    let today = crate::tenancy::today().await?;
    for ((to, email), (name, list)) in groups(opens, recipients) {
        let money = crate::support::money::euros_it;
        let (template, payload) = match list.as_slice() {
            [o] => (
                if o.due_date < today {
                    "installment-overdue"
                } else {
                    "installment-due"
                },
                json!({"name": name, "person": o.person_name, "description": o.description,
                       "amount": money(o.left_cents),
                       "date": o.due_date.format("%d/%m/%Y").to_string(), "tenant": tenant_name}),
            ),
            _ => (
                "installments-summary",
                json!({"name": name, "count": list.len(),
                       "total": money(list.iter().map(|o| o.left_cents).sum()),
                       "list": summary_list(&list, today, locale), "tenant": tenant_name}),
            ),
        };
        enqueue_email(NewEmail {
            source: None,
            person_id: Some(to),
            recipient: &email,
            template,
            locale,
            payload,
        })
        .await?;
    }
    Ok(())
}

/// Le rate da avvisare subito, fuori dalla politica, con i motivi di chi si salta: annullata o
/// sconosciuta (`not_found`), già pagata (`payment.invalid`), nessuno con un'email
/// (`contact.email_invalid`). Non scrive nulla: serve all'invio e alla sua anteprima.
pub(crate) async fn plan_now(
    ids: &[Uuid],
) -> Result<(Plan, Vec<crate::actions::batch::SkippedItem>), AppError> {
    let ids = crate::actions::batch::ids(ids)?;
    let mut opens = vec![];
    let mut skipped = vec![];
    let skip = |id, e: AppError| crate::actions::batch::SkippedItem {
        id,
        reason: e.client_code().unwrap_or_default(),
    };
    for id in ids {
        match open_installment(id).await? {
            None => skipped.push(skip(id, AppError::NotFound)),
            Some(o) if o.left_cents <= 0 => {
                skipped.push(skip(id, AppError::PaymentInvalid("rata già pagata".into())))
            }
            Some(o) => opens.push(o),
        }
    }
    let recipients = recipients(opens.iter().map(|o| o.person_id).collect()).await?;
    let (opens, nobody): (Vec<Open>, Vec<Open>) = opens
        .into_iter()
        .partition(|o| recipients.get(&o.person_id).is_some_and(|l| !l.is_empty()));
    skipped.extend(
        nobody
            .into_iter()
            .map(|o| skip(o.id, AppError::ContactEmailInvalid)),
    );
    Ok((Plan { opens, recipients }, skipped))
}

/// Manda subito gli avvisi delle rate pianificate e li segna fra gli avvisi partiti, così il giro
/// notturno non li ripete lo stesso giorno.
pub(crate) async fn remind_now(
    plan: &Plan,
    tenant_name: &str,
    locale: &str,
) -> Result<(), AppError> {
    let today = crate::tenancy::today().await?;
    send_grouped(
        &plan.opens.iter().collect::<Vec<_>>(),
        &plan.recipients,
        tenant_name,
        locale,
    )
    .await?;
    for o in &plan.opens {
        let late = (today - o.due_date).num_days();
        let kind = if late > 0 { "notice" } else { "reminder" };
        // SQL: `on conflict do nothing`, l'avviso di oggi può essere già partito
        crate::sql::query(
            "insert into dunning_log (installment_id, kind, days) values ($1, $2, $3)
             on conflict (tenant_id, installment_id, kind, days) do nothing",
        )
        .bind(o.id)
        .bind(kind)
        .bind(late.abs() as i32)
        .exec()
        .await?;
    }
    Ok(())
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
