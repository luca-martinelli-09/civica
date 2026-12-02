use laravel::model::model;
use laravel::str::Uuid;

/// Voce di un elenco di opzioni; quelle tolte si disattivano, così lo storico resta leggibile.
#[model(table = "option_item")]
pub struct OptionItem {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub option_list_id: Uuid,
    pub code: String,
    pub label_i18n: serde_json::Value,
    #[default]
    pub sort: i32,
    #[default]
    pub active: bool,
    #[default]
    pub attrs: serde_json::Value,
}
