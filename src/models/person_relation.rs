use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

/// Relazione di una persona verso un'altra persona o un'organizzazione; si chiude con una data.
#[model(table = "person_relation")]
pub struct PersonRelation {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub relation_type_id: Uuid,
    pub person_id: Uuid,
    pub related_person_id: Option<Uuid>,
    pub related_organization_id: Option<Uuid>,
    pub role: Option<String>,
    #[default]
    pub valid_from: Date,
    pub valid_to: Option<Date>,
    pub note: Option<String>,
}

pub struct PersonRelationPolicy;

#[policy]
impl PersonRelationPolicy {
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
