use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::models::Person;
use crate::permissions::PERSON_MERGE;

/// Fusione di due schede della stessa persona: si annulla entro `undo_until`.
#[model(table = "person_merge")]
pub struct PersonMerge {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub kept_person_id: Uuid,
    pub merged_person_id: Uuid,
    /// Per ogni campo i due valori e quello scelto.
    pub resolution: serde_json::Value,
    pub operation_id: Uuid,
    pub merged_by_account_id: Option<Uuid>,
    #[default]
    pub merged_at: Timestamp,
    pub undo_until: Timestamp,
    pub undone_at: Option<Timestamp>,
    pub undone_by_account_id: Option<Uuid>,

    #[belongs_to(foreign_key = "merged_person_id")]
    pub merged_person: BelongsTo<Person>,
}

impl PersonMerge {
    /// Le fusioni che si possono ancora annullare.
    pub fn is_undoable() -> laravel::db::Condition {
        PersonMerge::undone_at.is_null() & PersonMerge::undo_until.is_future()
    }
}

pub struct PersonMergePolicy;

#[policy]
impl PersonMergePolicy {
    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_MERGE).await
    }

    pub async fn update(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_MERGE).await
    }
}
