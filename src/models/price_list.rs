use laravel::model::{HasMany, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

/// Tariffario delle prenotazioni di uno spazio, con le sue voci.
#[model(table = "price_list")]
pub struct PriceList {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name: String,
    #[default]
    pub revenue_nature_code: String,
    #[default]
    pub created_at: Timestamp,

    #[has_many]
    pub items: HasMany<PriceListItem>,
}

/// Voce di un tariffario: a persona, per turno, con la condizione su chi prenota.
#[model(table = "price_list_item")]
pub struct PriceListItem {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub price_list_id: Uuid,
    pub code: String,
    pub label: String,
    pub amount_cents: i64,
    pub condition: Option<Value>,
    #[default]
    pub sort: i16,
    pub capacity: Option<i32>,
}
