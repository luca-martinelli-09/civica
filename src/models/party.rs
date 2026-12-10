use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Il soggetto dell'anagrafica unica: una persona o un'organizzazione, con lo stesso id della sua
/// scheda. Per ora si legge soltanto: lo tengono allineato i trigger `sync_party`.
#[model(table = "party")]
pub struct Party {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub kind: String,
    pub display_name: String,
    pub tax_code: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    #[default]
    pub created_at: Timestamp,
    pub archived_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
}
