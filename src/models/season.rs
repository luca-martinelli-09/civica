use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};
use crate::structure::SeasonStatus;

/// Stagione dell'ente (es. `2026/27`), dove stanno le offerte.
#[model(table = "season")]
pub struct Season {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub starts_on: Date,
    pub ends_on: Date,
    #[default]
    pub status: SeasonStatus,
}

pub struct SeasonPolicy;

#[policy]
impl SeasonPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
