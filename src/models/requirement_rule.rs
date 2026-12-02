use laravel::model::model;
use laravel::str::Uuid;
use serde_json::Value;

/// Requisito per iscriversi, di un tipo di offerta o di un'offerta (che sostituisce quello del
/// tipo con lo stesso codice).
#[model(table = "requirement_rule")]
pub struct RequirementRule {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub offer_type_id: Option<Uuid>,
    pub offer_id: Option<Uuid>,
    pub code: String,
    pub name_i18n: Value,
    pub category: Option<String>,
    pub condition: Value,
    /// `info`, `warn`, `approval`, `waitlist`, `block`.
    #[default]
    pub severity: String,
    #[default]
    pub sort: i32,
    pub script: Option<String>,
}
