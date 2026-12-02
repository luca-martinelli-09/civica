use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Enum, sqlx::Type, utoipa::ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum GuardianKind {
    Parent,
    LegalGuardian,
    Other,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Enum, sqlx::Type, utoipa::ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    Majority,
    Restriction,
    Death,
    Other,
}

/// Tutela fra due persone: si chiude con una data e un motivo, mai cancellata.
#[model(table = "guardianship")]
pub struct Guardianship {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub guardian_id: Uuid,
    pub ward_id: Uuid,
    #[default]
    pub kind: GuardianKind,
    #[default]
    pub can_view: bool,
    #[default]
    pub can_enroll: bool,
    #[default]
    pub can_pay: bool,
    #[default]
    pub receives_communications: bool,
    #[default]
    pub valid_from: Date,
    pub valid_to: Option<Date>,
    pub restriction_note: Option<String>,
    #[default]
    pub can_sign: bool,
    pub end_reason: Option<EndReason>,
}

impl Guardianship {
    pub fn is_open() -> laravel::db::Condition {
        Guardianship::valid_to.is_null()
    }
}

pub struct GuardianshipPolicy;

#[policy]
impl GuardianshipPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }

    pub async fn update(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }
}
