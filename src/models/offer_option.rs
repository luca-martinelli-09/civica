use laravel::model::model;
use laravel::str::Uuid;
use serde_json::Value;

/// Opzione di un'offerta (turno, settimana, laboratorio…), con quante scelte si fanno.
#[model(table = "offer_option")]
pub struct OfferOption {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub offer_id: Uuid,
    pub code: String,
    pub label_i18n: Value,
    #[default]
    pub min_choices: i16,
    #[default]
    pub max_choices: i16,
    /// Opzione ripetuta per ogni scelta di un'altra (un laboratorio per ogni settimana).
    pub per_choice_of_option_id: Option<Uuid>,
    #[default]
    pub sort: i32,
    #[default]
    pub no_repeat: bool,
}
