use laravel::model::model;
use laravel::str::Uuid;

/// Tipo di unità organizzativa (sezione sportiva, scuola, gruppo…).
#[model(table = "unit_type")]
pub struct UnitType {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name_i18n: serde_json::Value,
}
