use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::permissions::DOMAIN_MANAGE;

/// Dominio proprio di un ente, verificato con un record TXT. È della piattaforma (senza RLS):
/// le query filtrano sull'ente a mano.
#[model(table = "platform.tenant_domain")]
pub struct TenantDomain {
    #[key]
    pub host: String,
    pub tenant_id: Uuid,
    #[default]
    pub status: String,
    pub verification_token: String,
    pub verified_at: Option<Timestamp>,
    pub last_checked_at: Option<Timestamp>,
    #[default]
    pub is_primary: bool,
    #[default]
    pub allow_backoffice: bool,
}

pub struct TenantDomainPolicy;

#[policy]
impl TenantDomainPolicy {
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(DOMAIN_MANAGE).await
    }
}
