use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

/// Un ruolo dato a un account, con le date (una delega temporanea ha la data di fine) e, per i
/// ruoli limitati, la sezione o il gruppo.
#[model(table = "role_assignment")]
pub struct RoleAssignment {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub account_id: Uuid,
    pub role_id: Uuid,
    pub legal_entity_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    pub offer_id: Option<Uuid>,
    #[default]
    pub valid_from: Date,
    pub valid_to: Option<Date>,
    pub note: Option<String>,
    pub office_id: Option<Uuid>,
    pub standing_group_id: Option<Uuid>,
}
