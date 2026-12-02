use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;

use crate::auth::CurrentAccount;
use crate::permissions::ROLE_MANAGE;

/// Ruolo dell'ente: permessi (in `role_permission`) e un limite (`reach`: `all`, `section`,
/// `group`, `own`). Il ruolo di sistema `admin` ha tutti i permessi.
#[model(table = "role")]
pub struct Role {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub key: String,
    pub name_i18n: serde_json::Value,
    #[default]
    pub is_system: bool,
    #[default]
    pub reach: String,
}

pub struct RolePolicy;

#[policy]
impl RolePolicy {
    /// Ruoli e assegnazioni.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(ROLE_MANAGE).await
    }
}
