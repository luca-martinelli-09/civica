//! L'immagine di un progetto: PNG, JPEG o WebP fino a 512 KB, una sola. La carica e la toglie chi
//! gestisce i progetti; la vede chi li legge.

use axum::body::Bytes;
use axum::response::Response;
use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;

use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, ProjectPolicy};

/// L'immagine del progetto (il file nel corpo); sostituisce la precedente. Permesso `project.manage`.
#[utoipa::path(put, path = "/projects/{project}/image", tag = "projects", params(("project" = Uuid, Path)),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`image.invalid`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    project: models::Project,
    body: Bytes,
) -> laravel::Result<NoContent> {
    current.authorize(ProjectPolicy::manage, ()).await?;
    media::add(
        Collection::ProjectAvatar,
        project.id,
        "avatar",
        &body,
        None,
        false,
        Some(current.id),
    )
    .await?;
    Ok(NoContent)
}

/// Toglie l'immagine del progetto. Permesso `project.manage`.
#[utoipa::path(delete, path = "/projects/{project}/image", tag = "projects", params(("project" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    project: models::Project,
) -> laravel::Result<NoContent> {
    current.authorize(ProjectPolicy::manage, ()).await?;
    media::clear(Collection::ProjectAvatar, project.id).await?;
    Ok(NoContent)
}

/// L'immagine del progetto. Permesso `project.read`.
#[utoipa::path(get, path = "/projects/{project}/image", tag = "projects", params(("project" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<u8>, content_type = "image/*"), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(current: CurrentAccount, project: models::Project) -> laravel::Result<Response> {
    current.authorize(ProjectPolicy::view_any, ()).await?;
    let m = media::first(Collection::ProjectAvatar, project.id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(media::serve_image(&m).await?)
}
