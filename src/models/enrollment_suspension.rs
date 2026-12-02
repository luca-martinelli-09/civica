use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// Sospensione di un'iscrizione, con l'effetto sulle rate e lo stato a cui torna alla ripresa.
#[model(table = "enrollment_suspension")]
pub struct EnrollmentSuspension {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub enrollment_id: Uuid,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
    pub reason: String,
    /// `shift`, `due`, `reduce`.
    pub effect: String,
    pub previous_status: String,
    pub resumed_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
    #[default]
    pub created_by_account_id: Option<Uuid>,
}
