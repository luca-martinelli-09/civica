use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::INJURY_MANAGE;

/// Un infortunio: la persona, quando, in quale attività, e la denuncia all'assicurazione.
#[model(table = "injury")]
pub struct Injury {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    pub occurred_on: Date,
    /// Ora locale, se si sa (`18:30`).
    pub occurred_time: Option<String>,
    pub offer_id: Option<Uuid>,
    pub occurrence_id: Option<Uuid>,
    pub place: Option<String>,
    pub description: String,
    pub insurance_policy_id: Option<Uuid>,
    /// `to_report`, `reported`, `settled`, `rejected`, `not_needed`.
    #[default]
    pub claim_status: String,
    pub claim_number: Option<String>,
    pub claimed_on: Option<Date>,
    pub note: Option<String>,
    pub created_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
}

pub struct InjuryPolicy;

#[policy]
impl InjuryPolicy {
    /// Vedere e scrivere il registro: sono dati sanitari, un permesso solo.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(INJURY_MANAGE).await
    }
}
