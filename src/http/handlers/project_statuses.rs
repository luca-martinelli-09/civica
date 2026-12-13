//! Gli stati di un progetto (non archiviato), sostituiti tutti insieme.

use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::task_statuses::StatusesInput;
use crate::models::{self, ProjectPolicy};

/// Sostituisce gli stati del progetto (non archiviato). Permesso `project.manage`.
#[utoipa::path(put, path = "/projects/{project}/statuses", tag = "projects", params(("project" = Uuid, Path)),
    request_body = StatusesInput, security(("session" = [])),
    responses((status = 204, description = "Salvati"),
              (status = 400, body = ErrorBody, description = "`project.archived`, `project.status_in_use`, `project.statuses_incomplete`, `project.status_duplicate`, `project.status_invalid`, `structure.name_required`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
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
