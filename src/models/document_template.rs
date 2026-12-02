use laravel::auth::{Access, policy};
use laravel::model::{HasMany, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::models::IssuedDocument;
use crate::permissions::{PERSON_READ, TEMPLATE_CODE};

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

    /// I documenti emessi con questa versione.
    #[has_many]
    pub issued: HasMany<IssuedDocument>,
}

pub struct DocumentTemplatePolicy;

#[policy]
impl DocumentTemplatePolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    /// Nuovi modelli e versioni, col codice HTML.
    pub async fn code(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(TEMPLATE_CODE).await
    }
}
