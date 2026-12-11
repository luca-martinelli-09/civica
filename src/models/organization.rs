use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

/// Un'organizzazione esterna: Comune, azienda, parrocchia, associazione.
#[model(table = "organization")]
pub struct Organization {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub name: String,
    pub kind: Option<String>,
    pub tax_code: Option<String>,
    pub vat_number: Option<String>,
    pub sdi_code: Option<String>,
    pub pec: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    #[default]
    pub custom: serde_json::Value,
    #[default]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub custom_special_enc: Option<Vec<u8>>,
    pub deleted_at: Option<Timestamp>,
    pub deleted_by_account_id: Option<Uuid>,
    pub merged_into_organization_id: Option<Uuid>,
}

impl Organization {
    /// Le organizzazioni dell'anagrafica: non nel cestino, non unite in un'altra scheda.
    pub fn is_current() -> laravel::db::Condition {
        Organization::deleted_at.is_null() & Organization::merged_into_organization_id.is_null()
    }
}

pub struct OrganizationPolicy;

#[policy]
impl OrganizationPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }

    /// Una scheda nel cestino o unita in un'altra si legge soltanto.
    pub async fn update(
        account: &CurrentAccount,
        organization: &Organization,
    ) -> laravel::Result<Access> {
        if organization.deleted_at.is_some() || organization.merged_into_organization_id.is_some() {
            return Ok(Access::deny_as_not_found());
        }
        account.permits(PERSON_WRITE).await
    }
}
