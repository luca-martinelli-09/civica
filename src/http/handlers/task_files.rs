//! Allegati delle cose da fare: fino a 30 per cosa da fare, PDF e immagini fino a 10 MB riconosciuti
//! dai primi byte, come i file dei beni. Li vede, carica e toglie chi lavora sulla cosa da fare
//! (`project.read` o assegnato).

use axum::body::Bytes;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::document_files::safe_name;
use crate::actions::media::{self, Collection};
use crate::actions::tasks;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Query;
use crate::http::handlers::document_files::FileQuery;
use crate::http::handlers::project_tasks::ensure_work;
use crate::http::handlers::structure::Saved;
use crate::models;
use crate::support::time::to_utc;

#[derive(Serialize, utoipa::ToSchema)]
pub struct TaskFileInfo {
    pub id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: i32,
    pub created_at: DateTime<Utc>,
}

/// I file della cosa da fare, dai più recenti.
pub(crate) async fn files_of(task: Uuid) -> laravel::Result<Vec<TaskFileInfo>> {
    Ok(media::list(Collection::TaskFiles, task)
        .await?
        .into_iter()
        .map(|f| TaskFileInfo {
            id: f.id,
            file_name: f.file_name,
            content_type: f.content_type,
            size_bytes: f.size_bytes.unwrap_or_default(),
            created_at: to_utc(f.created_at),
        })
        .collect())
}

/// I file della cosa da fare. Permesso `project.read` o essere tra gli assegnati.
#[utoipa::path(get, path = "/tasks/{task}/files", tag = "projects", params(("task" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<TaskFileInfo>), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    task: models::Task,
) -> laravel::Result<Json<Vec<TaskFileInfo>>> {
    ensure_work(&current, task.id).await?;
    Ok(Json(files_of(task.id).await?))
}

/// Aggiunge un allegato (il file nel corpo). Permesso `project.read` o essere tra gli assegnati.
#[utoipa::path(post, path = "/tasks/{task}/files", tag = "projects", params(("task" = Uuid, Path), FileQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`document.file_invalid` (con `detail`)"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    task: models::Task,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> laravel::Result<Created<Saved>> {
    ensure_work(&current, task.id).await?;
    tasks::ensure_writable(task.id).await?;
    let file = media::add(
        Collection::TaskFiles,
        task.id,
        &q.name,
        &body,
        None,
        false,
        Some(current.id),
    )
    .await?;
    Ok(Created(Saved { id: file.id }))
}

/// Il file e la sua cosa da fare, per chi ci lavora (un id di un altro modello non è un file).
async fn find(current: &CurrentAccount, id: Uuid) -> Result<(models::Media, Uuid), AppError> {
    let m = models::Media::find(id).await?.ok_or(AppError::NotFound)?;
    let task = m.model_id;
    let m = media::find(Collection::TaskFiles, task, id).await?;
    ensure_work(current, task).await?;
    Ok((m, task))
}

/// Il file, da vedere nel browser. Permesso `project.read` o essere tra gli assegnati.
#[utoipa::path(get, path = "/task-files/{task_file}", tag = "projects", params(("task_file" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<u8>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    let (m, _) = find(&current, id).await?;
    let data = media::read(&m).await?;
    let safe = safe_name(&m.file_name);
    Ok((
        [
            (header::CONTENT_TYPE, m.content_type),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{safe}\""),
            ),
            (header::CACHE_CONTROL, "private, max-age=3600".into()),
        ],
        data,
    )
        .into_response())
}

/// Toglie un allegato. Permesso `project.read` o essere tra gli assegnati.
#[utoipa::path(delete, path = "/task-files/{task_file}", tag = "projects", params(("task_file" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let (m, task) = find(&current, id).await?;
    tasks::ensure_writable(task).await?;
    media::delete(m).await?;
    Ok(NoContent)
}
