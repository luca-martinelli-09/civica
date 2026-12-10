use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::PRACTICE_MANAGE;

/// Pratica (servizio a terzi, sponsor, patrocinio, contributo pubblico) negli stati del suo tipo.
// `practice_type` ha gli stati in un jsonb: resta senza modello, letto e scritto in SQL.
#[model(table = "practice")]
pub struct Practice {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub practice_type_id: Uuid,
    pub legal_entity_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub person_id: Option<Uuid>,
    pub title: String,
    pub state: String,
    pub amount_cents: Option<i64>,
    pub due_on: Option<Date>,
    /// L'incasso: per i contributi pubblici è quello che va in trasparenza.
    pub received_on: Option<Date>,
    pub received_cents: Option<i64>,
    #[default]
    pub published: bool,
    pub note: Option<String>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
    pub deleted_at: Option<Timestamp>,
}

impl Practice {
    /// Non nel cestino.
    pub fn is_kept() -> laravel::db::Condition {
        Practice::deleted_at.is_null()
    }
}

/// Pratiche e loro tipi: `practice.manage`.
pub struct PracticePolicy;

#[policy]
impl PracticePolicy {
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PRACTICE_MANAGE).await
    }
}
