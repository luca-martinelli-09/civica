//! Progetti: raggruppano le cose da fare e hanno i loro stati, copiati da quelli dell'ente.

use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::actions::project_avatar::{check_color, check_icon};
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

#[derive(sqlx::FromRow)]
struct SummaryRow {
    id: Uuid,
    name: String,
    description: Option<String>,
    color: Option<String>,
    icon: Option<String>,
    image_id: Option<Uuid>,
    archived: bool,
    open_count: i64,
    waiting_count: i64,
    overdue_count: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ProjectSummary {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// `#rrggbb`.
    pub color: Option<String>,
    /// Nome di un'icona Lucide (kebab-case).
    pub icon: Option<String>,
    /// Indirizzo dell'immagine; cambia a ogni nuova immagine.
    pub image_url: Option<String>,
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
    pub color: Option<String>,
    pub icon: Option<String>,
    pub image_url: Option<String>,
    pub archived: bool,
    pub statuses: Vec<Status>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ProjectInput {
    pub name: String,
    pub description: Option<String>,
    /// `#rrggbb` con cifre minuscole: `project.color_invalid`.
    pub color: Option<String>,
    /// Un'icona dell'elenco: `project.icon_invalid`.
    pub icon: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ProjectUpdateInput {
    pub name: String,
    pub description: Option<String>,
    /// Come `description`, la modifica sostituisce tutto: senza colore o con `null` lo toglie.
    pub color: Option<String>,
    /// Come `color`.
    pub icon: Option<String>,
    pub archived: bool,
}

fn name(raw: &str) -> Result<String, AppError> {
    crate::http::handlers::structure::required(raw)
}

/// Colore e icona dell'input: tolti gli spazi, vuoti = nessuno, gli altri valori devono essere ammessi.
fn look(
    color: Option<String>,
    icon: Option<String>,
) -> Result<(Option<String>, Option<String>), AppError> {
    let (color, icon) = (optional(color), optional(icon));
    color.as_deref().map(check_color).transpose()?;
    icon.as_deref().map(check_icon).transpose()?;
    Ok((color, icon))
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
        "select p.id, p.name, p.description, p.color, p.icon, p.archived_at is not null as archived,
                (select m.id from media m where m.model_type = $2 and m.model_id = p.id
                   and m.collection = $3 order by m.created_at desc limit 1) as image_id,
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
    .bind(Collection::ProjectAvatar.model_type())
    .bind(Collection::ProjectAvatar.name())
    .all::<SummaryRow>()
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| ProjectSummary {
                image_url: media::versioned(&format!("/api/projects/{}/image", r.id), r.image_id),
                id: r.id,
                name: r.name,
                description: r.description,
                color: r.color,
                icon: r.icon,
                archived: r.archived,
                open_count: r.open_count,
                waiting_count: r.waiting_count,
                overdue_count: r.overdue_count,
            })
            .collect(),
    ))
}

/// Nuovo progetto, con gli stati dell'ente copiati. Permesso `project.manage`.
#[utoipa::path(post, path = "/projects", tag = "projects", request_body = ProjectInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.name_required`, `project.color_invalid`, `project.icon_invalid`"),
              (status = 403, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<ProjectInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(ProjectPolicy::manage, ()).await?;
    let (color, icon) = look(input.color, input.icon)?;
    let id = create!(models::Project {
        name: name(&input.name)?,
        description: optional(input.description),
        color: color,
        icon: icon,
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
    let avatar = media::first(Collection::ProjectAvatar, project.id).await?;
    Ok(Json(ProjectDetail {
        image_url: media::url(
            &format!("/api/projects/{}/image", project.id),
            avatar.as_ref(),
        ),
        statuses: statuses_of(Some(project.id)).await?,
        id: project.id,
        name: project.name,
        description: project.description,
        color: project.color,
        icon: project.icon,
        archived: project.archived_at.is_some(),
    }))
}

/// Modifica il progetto; `archived` lo archivia o lo riapre. Permesso `project.manage`.
#[utoipa::path(put, path = "/projects/{project}", tag = "projects", params(("project" = Uuid, Path)),
    request_body = ProjectUpdateInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`structure.name_required`, `project.color_invalid`, `project.icon_invalid`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut project: models::Project,
    Valid(input): Valid<ProjectUpdateInput>,
) -> laravel::Result<NoContent> {
    current.authorize(ProjectPolicy::manage, ()).await?;
    let (color, icon) = look(input.color, input.icon)?;
    let archived_at = match (input.archived, project.archived_at) {
        (true, None) => Some(laravel::time::Timestamp::now()),
        (true, at) => at,
        (false, _) => None,
    };
    update!(project {
        name: name(&input.name)?,
        description: optional(input.description),
        color: color,
        icon: icon,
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
