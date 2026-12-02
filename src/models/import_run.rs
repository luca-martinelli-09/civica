use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::DATA_IMPORT;

// `import_row` passa dal query builder: la sua chiave (uuidv7) la dà il database, e l'annullo
// cancella le righe in ordine inverso di creazione.

/// Un file da importare: caricato, provato, importato o annullato.
#[model(table = "import_run")]
pub struct ImportRun {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    /// `members`, `installments`, `loans`, `civicrm`.
    pub kind: String,
    pub file_name: String,
    /// Il file cifrato sul disco (`files`).
    pub path: String,
    /// `ready`, `done`, `undone`.
    #[default]
    pub status: String,
    pub mapping: Option<Value>,
    /// Il report di quadratura dell'ultima prova o dell'import.
    pub report: Option<Value>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
    pub imported_at: Option<Timestamp>,
    pub undone_at: Option<Timestamp>,
}

pub struct ImportPolicy;

#[policy]
impl ImportPolicy {
    /// Caricare, provare, importare e annullare.
    pub async fn import(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(DATA_IMPORT).await
    }
}
