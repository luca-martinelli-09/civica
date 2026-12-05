use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::PERSON_WRITE;

/// Relazione fra due organizzazioni (es. il Comune patrocina la Pro Loco); si chiude con una data.
#[model(table = "organization_relation")]
pub struct OrganizationRelation {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub relation_type_id: Uuid,
    pub organization_id: Uuid,
    pub related_organization_id: Uuid,
    pub role: Option<String>,
    #[default]
    pub valid_from: Date,
    pub valid_to: Option<Date>,
    pub note: Option<String>,
}

pub struct OrganizationRelationPolicy;

#[policy]
impl OrganizationRelationPolicy {
    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }

    pub async fn update(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }
}
