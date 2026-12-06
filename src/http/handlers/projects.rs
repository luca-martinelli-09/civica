//! Progetti: raggruppano le cose da fare e hanno i loro stati, copiati da quelli dell'ente.

use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::tasks;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::{Saved, optional};
use crate::http::handlers::task_statuses::{Status, StatusesInput, statuses_of};
use crate::http::{Query, Valid};
use crate::models::{self, ProjectPolicy};
use crate::sql::Fetch as _;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ProjectsQuery {
    /// `true` per i progetti archiviati; di norma quelli attivi.
    pub archived: Option<bool>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ProjectSummary {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub archived: bool,
    /// Cose da fare in uno stato `open`.
    pub open_count: i64,
    /// Cose da fare in uno stato `waiting`.
    pub waiting_count: i64,
    /// Con scadenza passata e non chiuse.
    pub overdue_count: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ProjectDetail {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub archived: bool,
    pub statuses: Vec<Status>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ProjectInput {
    pub name: String,
    pub description: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ProjectUpdateInput {
    pub name: String,
    pub description: Option<String>,
    pub archived: bool,
}

fn name(raw: &str) -> Result<String, AppError> {
    crate::http::handlers::structure::required(raw)
}

/// Elenco dei progetti con i conteggi. Permesso `project.read`.
#[utoipa::path(get, path = "/projects", tag = "projects", params(ProjectsQuery),
    security(("session" = [])),
    responses((status = 200, body = Vec<ProjectSummary>), (status = 403, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ProjectsQuery>,
) -> laravel::Result<Json<Vec<ProjectSummary>>> {
    current.authorize(ProjectPolicy::view_any, ()).await?;
    // SQL: conteggi per categoria dello stato e scadenze in un solo passaggio
    let rows = crate::sql::query(
        "select p.id, p.name, p.description, p.archived_at is not null as archived,
                count(*) filter (where s.category = 'open') as open_count,
                count(*) filter (where s.category = 'waiting') as waiting_count,
                count(*) filter (where s.category <> 'closed' and t.due_on < (now() at time zone 'Europe/Rome')::date) as overdue_count
         from project p
         left join task t on t.project_id = p.id
         left join task_status s on s.id = t.status_id
         where (p.archived_at is not null) = $1
         group by p.tenant_id, p.id order by lower(p.name), p.id",
    )
    .bind(q.archived.unwrap_or(false))
    .all()
    .await?;
    Ok(Json(rows))
}

/// Nuovo progetto, con gli stati dell'ente copiati. Permesso `project.manage`.
#[utoipa::path(post, path = "/projects", tag = "projects", request_body = ProjectInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.name_required`"),
              (status = 403, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<ProjectInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(ProjectPolicy::manage, ()).await?;
    let id = create!(models::Project {
        name: name(&input.name)?,
        description: optional(input.description),
        created_by_account_id: Some(current.id),
    })
    .await?
    .id;
    tasks::copy_default_statuses(id).await?;
    Ok(Created(Saved { id }))
}

/// Un progetto con i suoi stati. Permesso `project.read`.
#[utoipa::path(get, path = "/projects/{project}", tag = "projects", params(("project" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = ProjectDetail), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    project: models::Project,
) -> laravel::Result<Json<ProjectDetail>> {
    current.authorize(ProjectPolicy::view_any, ()).await?;
    Ok(Json(ProjectDetail {
        statuses: statuses_of(Some(project.id)).await?,
        id: project.id,
        name: project.name,
        description: project.description,
        archived: project.archived_at.is_some(),
    }))
}

/// Modifica il progetto; `archived` lo archivia o lo riapre. Permesso `project.manage`.
#[utoipa::path(put, path = "/projects/{project}", tag = "projects", params(("project" = Uuid, Path)),
    request_body = ProjectUpdateInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`structure.name_required`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut project: models::Project,
    Valid(input): Valid<ProjectUpdateInput>,
) -> laravel::Result<NoContent> {
    current.authorize(ProjectPolicy::manage, ()).await?;
    let archived_at = match (input.archived, project.archived_at) {
        (true, None) => Some(laravel::time::Timestamp::now()),
        (true, at) => at,
        (false, _) => None,
    };
    update!(project {
        name: name(&input.name)?,
        description: optional(input.description),
        archived_at: archived_at,
    })
    .await?;
    Ok(NoContent)
}

/// Sostituisce gli stati del progetto (non archiviato). Permesso `project.manage`.
#[utoipa::path(put, path = "/projects/{project}/statuses", tag = "projects", params(("project" = Uuid, Path)),
    request_body = StatusesInput, security(("session" = [])),
    responses((status = 204, description = "Salvati"),
              (status = 400, body = ErrorBody, description = "`project.archived`, `project.status_in_use`, `project.statuses_incomplete`, `project.status_duplicate`, `project.status_invalid`, `structure.name_required`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update_statuses(
    current: CurrentAccount,
    project: models::Project,
    Valid(input): Valid<StatusesInput>,
) -> laravel::Result<NoContent> {
    current.authorize(ProjectPolicy::manage, ()).await?;
    if project.archived_at.is_some() {
        return Err(AppError::ProjectArchived.into());
    }
    input.apply(Some(project.id)).await?;
    Ok(NoContent)
}
