use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::{GOVERNANCE_MANAGE, PERSON_READ};

/// Organo dell'ente (assemblea, consiglio direttivo…), del tipo `body_type`.
#[model(table = "body")]
pub struct Body {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub legal_entity_id: Uuid,
    pub body_type_id: Uuid,
    pub name_i18n: Value,
    /// Nella pagina trasparenza pubblica.
    #[default]
    pub published: bool,
}

/// Carica in un organo; quando finisce resta nello storico.
#[model(table = "office")]
pub struct Office {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub body_id: Uuid,
    pub person_id: Uuid,
    /// Codice dell'elenco `office_roles`.
    pub role: String,
    pub appointed_by: Option<String>,
    #[default]
    pub starts_on: Date,
    pub term_ends_on: Option<Date>,
    pub runts_notified_on: Option<Date>,
    pub ended_on: Option<Date>,
    pub end_reason: Option<String>,
    pub compensation_cents: Option<i64>,
}

/// Voce da fare: il passaggio di consegne di una carica, un invito.
#[model(table = "task")]
pub struct Task {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub title: String,
    pub assignee_person_id: Option<Uuid>,
    pub due_on: Option<Date>,
    /// `open` o `done`.
    #[default]
    pub status: String,
    pub office_id: Option<Uuid>,
    pub item_code: Option<String>,
    pub done_at: Option<Timestamp>,
    pub done_by_person_id: Option<Uuid>,
    pub note: Option<String>,
    #[default]
    pub created_at: Timestamp,
}

/// Organi, cariche e consegne.
pub struct GovernancePolicy;

#[policy]
impl GovernancePolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(GOVERNANCE_MANAGE).await
    }
}
