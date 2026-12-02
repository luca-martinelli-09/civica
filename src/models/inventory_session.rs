use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Giro di inventario in un'ubicazione.
#[model(table = "inventory_session")]
pub struct InventorySession {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub location: String,
    #[default]
    pub started_at: Timestamp,
    pub closed_at: Option<Timestamp>,
    pub by_account_id: Option<Uuid>,
    pub note: Option<String>,
}

/// Un codice letto nel giro (anche di un bene non registrato) o un bene atteso e mancante.
#[model(table = "inventory_check")]
pub struct InventoryCheck {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub session_id: Uuid,
    pub asset_id: Option<Uuid>,
    pub code: String,
    /// `found`, `missing`, `changed`, `unregistered`.
    pub result: String,
    pub condition: Option<String>,
    #[default]
    pub at: Timestamp,
}
