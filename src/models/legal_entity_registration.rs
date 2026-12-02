use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

/// Iscrizione di un'entità giuridica a un registro (RAS, RUNTS, albo regionale…).
#[model(table = "legal_entity_registration")]
pub struct LegalEntityRegistration {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub registry: String,
    pub number: String,
    pub since: Option<Date>,
    pub until: Option<Date>,
}
