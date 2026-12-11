use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Un invio per email di un documento emesso: fattura, nota di credito o preventivo.
#[model(table = "document_email")]
pub struct DocumentEmail {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub fiscal_document_id: Option<Uuid>,
    pub estimate_id: Option<Uuid>,
    pub party_id: Option<Uuid>,
    /// Il documento come si legge: «Fattura 2026/0001».
    pub document: String,
    pub recipient: String,
    pub subject: String,
    pub message_id: Option<Uuid>,
    pub sent_by_account_id: Option<Uuid>,
    #[default]
    pub sent_at: Timestamp,
}
