use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use serde_json::Value;

/// Regola di prezzo (sconto o maggiorazione) con la condizione e il periodo di validità.
#[model(table = "price_rule")]
pub struct PriceRule {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name_i18n: Value,
    #[default]
    pub condition: Value,
    pub effect: Value,
    #[default]
    pub combinable: bool,
    #[default]
    pub priority: i32,
    pub valid_from: Option<Date>,
    pub valid_to: Option<Date>,
    #[default]
    pub active: bool,
}

impl PriceRule {
    /// Attiva e valida nel giorno.
    pub fn valid_on(day: Date) -> laravel::db::Condition {
        PriceRule::active.eq(true)
            & (PriceRule::valid_from.is_null() | PriceRule::valid_from.le(day))
            & (PriceRule::valid_to.is_null() | PriceRule::valid_to.ge(day))
    }
}
