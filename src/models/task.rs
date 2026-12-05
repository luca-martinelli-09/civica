use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// Stato di una cosa da fare: di un progetto, o dell'ente se `project_id` è vuoto.
#[model(table = "task_status")]
pub struct TaskStatus {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    pub name: String,
    /// `open`, `waiting` o `closed`.
    pub category: String,
    pub position: i32,
}

/// Cosa da fare, di un progetto o nella lista dell'ente.
#[model(table = "task")]
pub struct Task {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    pub status_id: Uuid,
    pub due_on: Option<Date>,
    #[default]
    pub position: i32,
    pub closed_at: Option<Timestamp>,
    pub closed_by_person_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
}

/// Chi se ne occupa.
#[model(table = "task_assignee")]
pub struct TaskAssignee {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub task_id: Uuid,
    pub person_id: Uuid,
}

/// Le persone o le organizzazioni coinvolte: una delle due.
#[model(table = "task_contact")]
pub struct TaskContact {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub task_id: Uuid,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
}

/// Allegato: il contenuto è cifrato sul disco (`files`), qui il percorso.
#[model(table = "task_file")]
pub struct TaskFile {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub task_id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: i32,
    pub path: String,
    pub uploaded_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
}
