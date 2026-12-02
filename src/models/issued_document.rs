use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::DocumentTemplate;

/// Un documento emesso: la versione del modello e i dati con cui è nato, così il PDF si rifà
/// identico.
#[model(table = "issued_document")]
pub struct IssuedDocument {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub document_template_id: Uuid,
    pub person_id: Option<Uuid>,
    pub data: serde_json::Value,
    pub verification_code: String,
    #[default]
    pub issued_at: Timestamp,
    pub issued_by_account_id: Option<Uuid>,

    #[belongs_to]
    pub document_template: BelongsTo<DocumentTemplate>,
}
