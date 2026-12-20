use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::permissions::EXPORT_MANAGE;

// `export_template` ha `columns` e `recipients` jsonb, che i modelli non hanno: resta senza modello.

/// Un file di un modello di esportazione, preparato a mano o nell'invio mensile.
#[model(table = "export_run")]
pub struct ExportRun {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub export_template_id: Uuid,
    /// `manual` o `schedule`.
    pub trigger: String,
    /// `queued`, `done`, `failed`.
    #[default]
    pub status: String,
    pub rows: Option<i32>,
    pub file_name: Option<String>,
    pub content_type: Option<String>,
    /// Il file cifrato sul disco (`files`).
    pub path: Option<String>,
    /// Il link dell'email: solo l'hash, scade con `expires_at`.
    pub token_hash: Option<Vec<u8>>,
    pub expires_at: Option<Timestamp>,
    pub error: Option<String>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
    pub authorization_hash: Option<Vec<u8>>,
}

pub struct ExportPolicy;

#[policy]
impl ExportPolicy {
    /// Modelli di esportazione, file e invii programmati.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(EXPORT_MANAGE).await
    }
}
