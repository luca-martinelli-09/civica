//! Lo spostamento di una cosa da fare in una colonna del progetto, a un posto.

use crate::http::Valid;
use laravel::http::NoContent;
use uuid::Uuid;

use crate::actions::tasks;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::project_tasks::ensure_work;
use crate::models;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MoveInput {
    pub status_id: Uuid,
    /// Il posto nella colonna, da 0; oltre la fine vale in fondo.
    pub position: i32,
}

/// Mette la cosa da fare in una colonna a un posto, e rinumera la colonna. Chiudere imposta
/// `closed_at` e chi l'ha chiusa. Permesso `project.read` o essere tra gli assegnati.
#[utoipa::path(post, path = "/tasks/{task}/move", tag = "projects", params(("task" = Uuid, Path)),
    request_body = MoveInput, security(("session" = [])),
    responses((status = 204, description = "Spostata"),
              (status = 400, body = ErrorBody, description = "`task.status_invalid`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    task: models::Task,
    Valid(input): Valid<MoveInput>,
) -> laravel::Result<NoContent> {
    ensure_work(&current, task.id).await?;
    tasks::ensure_writable(task.id).await?;
    tasks::move_to(task.id, input.status_id, input.position).await?;
    Ok(NoContent)
}
