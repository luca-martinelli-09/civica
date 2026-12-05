//! Stati delle cose da fare: quelli predefiniti dell'ente, copiati in ogni progetto nuovo.

use std::collections::BTreeMap;

use laravel::db::col;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::tasks::{self, StatusDraft};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::models::{self, ProjectPolicy};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Status {
    pub id: Uuid,
    pub name: String,
    /// `open`, `waiting` o `closed`.
    pub category: String,
    pub position: i32,
}

impl From<models::TaskStatus> for Status {
    fn from(s: models::TaskStatus) -> Self {
        Self {
            id: s.id,
            name: s.name,
            category: s.category,
            position: s.position,
        }
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TaskStatusInput {
    /// Vuoto per uno stato nuovo.
    pub id: Option<Uuid>,
    pub name: String,
    pub category: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct StatusesInput {
    /// L'ordine della lista è la posizione degli stati.
    pub statuses: Vec<TaskStatusInput>,
    /// Per ogni stato tolto che ha cose da fare, lo stato (della lista nuova) dove spostarle.
    #[serde(default)]
    pub moves: BTreeMap<Uuid, Uuid>,
}

impl StatusesInput {
    pub(crate) async fn apply(self, project: Option<Uuid>) -> Result<(), AppError> {
        let statuses = self
            .statuses
            .into_iter()
            .map(|s| StatusDraft {
                id: s.id,
                name: s.name,
                category: s.category,
            })
            .collect();
        tasks::replace_statuses(project, statuses, self.moves).await
    }
}

/// Gli stati di un progetto, o quelli dell'ente se `project` è vuoto, in ordine.
pub(crate) async fn statuses_of(project: Option<Uuid>) -> laravel::Result<Vec<Status>> {
    let query = models::TaskStatus::query();
    let query = match project {
        Some(p) => query.filter(col("project_id").eq(p)),
        None => query.filter(col("project_id").is_null()),
    };
    let rows = query.order_by("position").get().await?;
    Ok(rows.into_iter().map(Status::from).collect())
}

/// Stati predefiniti dell'ente (li crea al primo uso). Permesso `project.read`.
#[utoipa::path(get, path = "/task-statuses", tag = "projects", security(("session" = [])),
    responses((status = 200, body = Vec<Status>), (status = 403, body = ErrorBody)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Status>>> {
    current.authorize(ProjectPolicy::view_any, ()).await?;
    tasks::ensure_default_statuses().await?;
    Ok(Json(statuses_of(None).await?))
}

/// Sostituisce gli stati predefiniti dell'ente: i progetti già creati non cambiano.
/// Permesso `project.manage`.
#[utoipa::path(put, path = "/task-statuses", tag = "projects", request_body = StatusesInput,
    security(("session" = [])),
    responses((status = 204, description = "Salvati"),
              (status = 400, body = ErrorBody, description = "`project.status_in_use`, `project.statuses_incomplete`, `project.status_duplicate`, `project.status_invalid`, `structure.name_required`"),
              (status = 403, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Valid(input): Valid<StatusesInput>,
) -> laravel::Result<NoContent> {
    current.authorize(ProjectPolicy::manage, ()).await?;
    tasks::ensure_default_statuses().await?;
    input.apply(None).await?;
    Ok(NoContent)
}
