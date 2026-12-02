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

    pub async fn update(
        account: &CurrentAccount,
        _organization: &Organization,
    ) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }
}
