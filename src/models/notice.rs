use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

/// Informativa o regolamento, versionato per lingua: in bozza finché non si pubblica, poi non
/// cambia più.
#[model(table = "notice")]
pub struct Notice {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub kind: String,
    pub version: String,
    pub locale: String,
    pub title: String,
    pub body: String,
    pub published_at: Option<Timestamp>,
    pub retired_at: Option<Timestamp>,
    pub self_consent_age: Option<i16>,
    #[default]
    pub guardian_signature_rule: String,
    #[default]
    pub created_at: Timestamp,
}

pub struct NoticePolicy;

#[policy]
impl NoticePolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }

    pub async fn update(account: &CurrentAccount, _notice: &Notice) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
