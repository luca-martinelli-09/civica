use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Profilo della piattaforma applicato all'ente, con la versione.
#[model(table = "tenant_profile")]
pub struct TenantProfile {
    #[default]
    pub tenant_id: Uuid,
    #[key]
    pub profile_code: String,
    pub profile_version: i32,
    #[default]
    pub applied_at: Timestamp,
}
