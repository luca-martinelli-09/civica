use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

/// Rapporto di una persona con l'ente; si chiude con una data.
#[model(table = "person_relationship")]
pub struct PersonRelationship {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub relationship_type_id: Uuid,
    pub person_id: Uuid,
    pub section_id: Option<Uuid>,
    #[default]
    pub valid_from: Date,
    pub valid_to: Option<Date>,
    pub note: Option<String>,
    #[default]
    pub custom: serde_json::Value,
}

pub struct PersonRelationshipPolicy;

#[policy]
impl PersonRelationshipPolicy {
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
