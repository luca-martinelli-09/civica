use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Progetto: raggruppa le cose da fare e ha i suoi stati.
#[model(table = "project")]
pub struct Project {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub archived_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
}
