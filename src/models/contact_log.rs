use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// Un contatto avuto: chi è stato sentito, da chi, con quale mezzo e con che esito.
#[model(table = "contact_log")]
pub struct ContactLog {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub contacted_on: Date,
    pub by_person_id: Option<Uuid>,
    pub channel: String,
    pub subject: String,
    pub outcome: Option<String>,
    pub task_id: Option<Uuid>,
    pub created_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
}

/// Una parte del contatto: una persona o un'organizzazione.
#[model(table = "contact_log_party")]
pub struct ContactLogParty {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub contact_log_id: Uuid,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
}
