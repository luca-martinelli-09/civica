use laravel::model::model;
use laravel::str::Uuid;
use serde_json::Value;

/// Scelta di un'opzione, con il supplemento e i posti propri.
#[model(table = "offer_option_choice")]
pub struct OfferOptionChoice {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub offer_option_id: Uuid,
    pub code: String,
    pub label_i18n: Value,
    #[default]
    pub price_cents: i64,
    pub capacity: Option<i32>,
    pub parent_choice_id: Option<Uuid>,
    #[default]
    pub sort: i32,
    pub min_consecutive: Option<i16>,
    #[default]
    pub in_group_lessons: bool,
}
