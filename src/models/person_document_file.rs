use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Il file di un documento della persona (uno per documento), sul disco di Laravel: qui il percorso.
#[model(table = "person_document_file")]
pub struct PersonDocumentFile {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_document_id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: i32,
    pub sha256: String,
    /// I byte sono cifrati anche con la chiave del documento particolare (art. 9).
    pub encrypted: bool,
    pub path: String,
    pub uploaded_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
}
