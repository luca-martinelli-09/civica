//! Allegati delle cose da fare: fino a 30 per cosa da fare, PDF e immagini fino a 10 MB riconosciuti
//! dai primi byte, come i file dei beni. Li vede, carica e toglie chi lavora sulla cosa da fare
//! (`project.read` o assegnato).

use axum::body::Bytes;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::document_files::{MAX_BYTES, sniff};
use crate::actions::tasks;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Query;
use crate::http::handlers::document_files::FileQuery;
use crate::http::handlers::project_tasks::ensure_work;
use crate::http::handlers::structure::Saved;
use crate::models;
use crate::sql::Fetch as _;
use crate::support::time::to_utc;

const MAX_FILES: u64 = 30;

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
    Ok(models::TaskFile::query()
        .filter(models::TaskFile::task_id.eq(task))
        .order_by(models::TaskFile::created_at.desc())
        .get()
        .await?
        .into_iter()
        .map(|f| TaskFileInfo {
            id: f.id,
            file_name: f.file_name,
            content_type: f.content_type,
            size_bytes: f.size_bytes,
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
    let invalid = |why: &str| AppError::FileInvalid(why.into());
    if body.is_empty() || body.len() > MAX_BYTES {
        return Err(invalid("file vuoto o oltre 10 MB").into());
    }
    let kind = sniff(&body).ok_or_else(|| invalid("solo PDF, JPEG, PNG, WebP o HEIC"))?;
    let name: String = q.name.trim().chars().take(200).collect();
    if name.is_empty() {
        return Err(invalid("nome del file").into());
    }
    let count = models::TaskFile::query()
        .filter(models::TaskFile::task_id.eq(task.id))
        .count()
        .await?;
    if count >= MAX_FILES {
        return Err(invalid("al massimo 30 file per cosa da fare").into());
    }
    let path = crate::files::put(current.tenant.id, "cose-da-fare", &body).await?;
    let file = create!(models::TaskFile {
        task_id: task.id,
        file_name: &name,
        content_type: kind,
        size_bytes: body.len() as i32,
        path,
        uploaded_by_account_id: current.id,
    })
    .await?;
    Ok(Created(Saved { id: file.id }))
}

async fn find(current: &CurrentAccount, id: Uuid) -> laravel::Result<models::TaskFile> {
    let file = models::TaskFile::find(id)
        .await?
        .ok_or(AppError::NotFound)?;
    ensure_work(current, file.task_id).await?;
    Ok(file)
}

/// Il file, da vedere nel browser. Permesso `project.read` o essere tra gli assegnati.
#[utoipa::path(get, path = "/task-files/{task_file}", tag = "projects", params(("task_file" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<u8>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    let models::TaskFile {
        file_name: name,
        content_type: kind,
        path,
        ..
    } = find(&current, id).await?;
    let data = crate::files::get(current.tenant.id, "cose-da-fare", &path).await?;
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .-_()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok((
        [
            (header::CONTENT_TYPE, kind),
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
    let file = find(&current, id).await?;
    tasks::ensure_writable(file.task_id).await?;
    // SQL: `delete … returning path`: il file esce dal disco una volta sola
    let path: String = crate::sql::query("delete from task_file where id = $1 returning path")
        .bind(file.id)
        .scalar_optional()
        .await?
        .ok_or(AppError::NotFound)?;
    crate::files::forget(path).await?;
    Ok(NoContent)
}
