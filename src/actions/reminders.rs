//! Anteprima di promemoria e solleciti: chi riceverebbe cosa nei prossimi giorni, con le regole
//! salvate o con quelle che si stanno scrivendo. Non manda e non registra nulla; le scelte sono
//! le stesse dell'invio (`dunning::due_notice`, `documents::reminder_due`).

use chrono::{Days, NaiveDate};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::{documents, dunning};
use crate::error::AppError;

/// Un avviso che partirebbe.
#[derive(Serialize, utoipa::ToSchema)]
pub struct UpcomingReminder {
    /// Il giorno in cui parte.
    pub on: NaiveDate,
    /// Il tipo d'email: `installment-due`, `installment-overdue`, `document-expiring`, `document-expired`.
    pub template: String,
    pub person_id: Uuid,
    pub person_name: String,
    /// Per cosa: la descrizione dell'addebito o il tipo di documento.
    pub subject: String,
    /// La scadenza della rata o del documento.
    pub due_date: NaiveDate,
    /// Quanto resta della rata; assente per i documenti.
    pub left_cents: Option<i64>,
    /// Gli indirizzi a cui arriva; vuoto se nessuno ha un'email.
    pub recipients: Vec<String>,
}

/// Le regole che si stanno scrivendo, al posto di quelle salvate.
#[derive(Default)]
pub struct Draft {
    /// Entità giuridica e la sua politica dei solleciti.
    pub policy: Option<(Uuid, Value)>,
    /// Tipo di documento e i giorni dei suoi avvisi.
    pub document: Option<(Uuid, Vec<i32>)>,
}

/// Gli avvisi da oggi per `days` giorni, dal primo.
pub async fn upcoming(
    days: u64,
    draft: &Draft,
    locale: &str,
) -> Result<Vec<UpcomingReminder>, AppError> {
    let today = crate::tenancy::today().await?;
    let mut out = vec![];
    let open = dunning::with_balance().await?;
    let mut sent_of = dunning::already_sent(&open).await?;
    let to = dunning::recipients(open.iter().map(|o| o.person_id).collect()).await?;
    for mut o in open {
        if let Some((entity, policy)) = &draft.policy
            && *entity == o.legal_entity_id
        {
            o.entity_policy = Some(policy.clone());
        }
        let policy = dunning::policy_of(&o);
        let mut sent = sent_of.remove(&o.id).unwrap_or_default();
        for on in (0..=days).filter_map(|n| today.checked_add_days(Days::new(n))) {
            let Some((kind, day)) = dunning::due_notice(&policy, o.due_date, on, &sent) else {
                continue;
            };
            if kind == "reminder" && o.is_late_fee {
                continue;
            }
            sent.push((kind.to_owned(), day));
            out.push(UpcomingReminder {
                on,
                template: if kind == "notice" {
                    "installment-overdue"
                } else {
                    "installment-due"
                }
                .to_owned(),
                person_id: o.person_id,
                person_name: o.person_name.clone(),
                subject: o.description.clone(),
                due_date: o.due_date,
                left_cents: Some(o.left_cents),
                recipients: emails(to.get(&o.person_id)),
            });
        }
    }
    let expiring = documents::expiring(locale).await?;
    let to = documents::recipients(expiring.iter().map(|d| d.person_id).collect()).await?;
    for mut d in expiring {
        if let Some((kind, reminder_days)) = &draft.document
            && *kind == d.document_type_id
        {
            d.reminder_days = reminder_days.clone();
        }
        for n in 0..=days as i32 {
            let left = d.left - n;
            let Some(day) = documents::reminder_due(&d.reminder_days, left, &d.sent) else {
                continue;
            };
            d.sent.push(day);
            out.push(UpcomingReminder {
                on: today + Days::new(n as u64),
                template: if left < 0 {
                    "document-expired"
                } else {
                    "document-expiring"
                }
                .to_owned(),
                person_id: d.person_id,
                person_name: d.person_name.clone(),
                subject: d.type_name.clone(),
                due_date: d.expires_on,
                left_cents: None,
                recipients: emails(to.get(&d.person_id)),
            });
        }
    }
    out.sort_by(|a, b| (a.on, &a.person_name).cmp(&(b.on, &b.person_name)));
    Ok(out)
}

fn emails(people: Option<&dunning::Recipients>) -> Vec<String> {
    let people = people.into_iter().flatten();
    people.map(|(_, email, _)| email.clone()).collect()
}
