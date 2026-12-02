use laravel::model::model;
use laravel::str::Uuid;

/// Add-on di un'offerta: un'altra offerta che si compra solo insieme a questa.
#[model(table = "offer_addon")]
pub struct OfferAddon {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub offer_id: Uuid,
    pub addon_offer_id: Uuid,
}
