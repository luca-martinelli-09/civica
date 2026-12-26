use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime};
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::{OCCURRENCE_RECORD, OFFER_READ, PERSON_READ, covers_offer};

/// Lezione del registro: dal calendario dell'offerta, da un'assegnazione, un recupero o fuori
/// calendario. Occupa insegnante (vincolo di esclusione) e spazio.
#[model(table = "occurrence")]
pub struct Occurrence {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub offer_id: Uuid,
    pub schedule_id: Option<Uuid>,
    /// `schedule`, `recovery`, `extra`.
    #[default]
    pub origin: String,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub staff_person_id: Option<Uuid>,
    pub space_id: Option<Uuid>,
    /// Codice dello stato del registro; assente = da registrare.
    pub state: Option<String>,
    #[default]
    pub active: bool,
    pub recovers_occurrence_id: Option<Uuid>,
    #[default]
    pub content: Value,
    pub private_note: Option<String>,
    pub recorded_at: Option<Timestamp>,
    pub recorded_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
    pub assignment_id: Option<Uuid>,
    pub enrollment_id: Option<Uuid>,
    pub holiday_id: Option<Uuid>,
}

/// Diritto al recupero di una lezione, per un'iscrizione.
#[model(table = "recovery_credit")]
pub struct RecoveryCredit {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub enrollment_id: Uuid,
    pub source_occurrence_id: Uuid,
    /// `cancelled_by_staff`, `absence_with_notice`, `granted`.
    pub reason: String,
    pub granted_by_person_id: Option<Uuid>,
    pub expires_on: Option<Date>,
    pub used_by_occurrence_id: Option<Uuid>,
    /// `open`, `used`, `expired`, `void`.
    #[default]
    pub status: String,
    #[default]
    pub created_at: Timestamp,
}

/// Assegnazione di un'iscrizione a lezione individuale: insegnante, aula e orario da una data.
#[model(table = "assignment")]
pub struct Assignment {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub enrollment_id: Uuid,
    pub staff_person_id: Uuid,
    pub space_id: Option<Uuid>,
    /// Ora locale (Europe/Rome).
    pub dtstart: Option<DateTime>,
    pub rrule: Option<String>,
    pub valid_from: Date,
    pub valid_to: Option<Date>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
}

/// Chi vede e registra le lezioni: l'insegnante le sue, la segreteria tutte.
pub struct OccurrencePolicy;

#[policy]
impl OccurrencePolicy {
    /// L'insegnante della lezione, `person.read` o `offer.read`; per gli altri non c'è.
    pub async fn view(
        account: &CurrentAccount,
        occurrence: &Occurrence,
    ) -> laravel::Result<Access> {
        Ok(
            if Self::records(account, occurrence).await?
                || covers_offer(account.id, &[PERSON_READ, OFFER_READ], occurrence.offer_id).await?
            {
                Access::allow()
            } else {
                Access::deny_as_not_found()
            },
        )
    }

    /// L'insegnante della lezione o `occurrence.record`; per gli altri non c'è.
    pub async fn record(
        account: &CurrentAccount,
        occurrence: &Occurrence,
    ) -> laravel::Result<Access> {
        Ok(if Self::records(account, occurrence).await? {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        })
    }
}

impl OccurrencePolicy {
    /// Può registrare: è l'insegnante dell'occorrenza o ha `occurrence.record` su quell'offerta
    /// (un ruolo di sezione le lezioni della sezione; di gruppo o di chi segue, solo le sue).
    pub async fn records(
        account: &CurrentAccount,
        occurrence: &Occurrence,
    ) -> laravel::Result<bool> {
        Ok((occurrence.staff_person_id == Some(account.person_id)
            && !crate::actions::data::teaching::left(account.person_id).await?)
            || covers_offer(account.id, &[OCCURRENCE_RECORD], occurrence.offer_id).await?)
    }
}
