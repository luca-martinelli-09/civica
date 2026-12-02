use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Identità visiva di un'entità giuridica: colori e immagini (logo, firme) per impronta.
#[model(table = "branding")]
pub struct Branding {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub logo_sha256: Option<String>,
    #[default]
    pub primary_color: String,
    #[default]
    pub secondary_color: String,
    pub president_signature_sha256: Option<String>,
    pub secretary_signature_sha256: Option<String>,
    #[default]
    pub updated_at: Timestamp,
}
