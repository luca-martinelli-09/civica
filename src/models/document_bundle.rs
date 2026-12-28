use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

/// I documenti di più record in un solo PDF, preparato in background per chi l'ha chiesto.
#[model(table = "document_bundle")]
pub struct DocumentBundle {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub account_id: Uuid,
    /// `[{kind, id}]`, nell'ordine di stampa.
    pub items: Value,
    /// `queued`, `done`, `failed`.
    #[default]
    pub status: String,
    #[default]
    pub processed: i32,
    /// `[{id, reason}]`.
    #[default]
    pub skipped: Value,
    /// Il file cifrato sul disco (`files`); manca se nessun record aveva un documento.
    pub path: Option<String>,
    #[default]
    pub created_at: Timestamp,
}
