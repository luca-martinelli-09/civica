use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Un'immagine della carta intestata, per impronta: un documento emesso ritrova sempre quella
/// con cui è nato. Il contenuto è un file cifrato sul disco (`files`).
#[model(table = "brand_asset")]
pub struct BrandAsset {
    #[default]
    pub tenant_id: Uuid,
    #[key]
    pub sha256: String,
    pub content_type: String,
    pub path: String,
    #[default]
    pub created_at: Timestamp,
}
