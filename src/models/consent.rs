use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

/// Un atto di consenso o di revoca (`granted = false`): solo inserimenti, lo stato si calcola
/// dalla sequenza.
#[model(table = "consent")]
pub struct Consent {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    pub notice_id: Uuid,
    pub granted: bool,
    #[default]
    pub recorded_at: Timestamp,
    pub given_by_account_id: Option<Uuid>,
    /// `online` (dal portale, con il proprio account), `desk`, `paper` (modulo firmato),
    /// `paper_import`, `online_external` (un modulo web fuori dal portale), `email`, `import` (da un
    /// altro gestionale).
    pub channel: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    /// Il tutore; vuoto = l'interessato.
    pub given_by_person_id: Option<Uuid>,
    #[default]
    pub declaration: bool,
    /// Il giorno della firma; `recorded_at` è l'ora dell'inserimento.
    #[default]
    pub given_on: Date,
    /// Il modulo firmato, fra i documenti della persona.
    pub document_id: Option<Uuid>,
    pub note: Option<String>,
}

pub struct ConsentPolicy;

#[policy]
impl ConsentPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }
}
