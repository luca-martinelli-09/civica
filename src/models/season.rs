use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::{OFFER_READ, PERSON_READ, STRUCTURE_MANAGE};

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    laravel::prelude::Enum,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SeasonStatus {
    Draft,
    Open,
    Closed,
}

impl SeasonStatus {
    pub fn code(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }
}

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
        account.permits_any(&[PERSON_READ, OFFER_READ]).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
