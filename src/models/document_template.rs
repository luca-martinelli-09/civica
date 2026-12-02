use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Una versione di un modello di documento o email, o di un template (`layout`, `email_layout`):
/// HTML MiniJinja. Una modifica è una versione nuova; i documenti emessi ricordano la loro.
#[model(table = "document_template")]
pub struct DocumentTemplate {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub kind: String,
    pub version: i32,
    #[default]
    pub locale: String,
    pub name: String,
    pub paper: Option<String>,
    pub html: String,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
    pub guardian_signature_rule: Option<String>,
    #[default]
    pub fields: serde_json::Value,
    pub parent_code: Option<String>,
    pub subject: Option<String>,
    pub description: Option<String>,
}
