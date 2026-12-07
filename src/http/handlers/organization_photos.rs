//! La foto di un'organizzazione: PNG, JPEG o WebP fino a 512 KB, una sola. La carica e la toglie chi scrive
//! l'anagrafica; la vede chi la legge.

use axum::body::Bytes;
use axum::response::Response;
use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;

use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, OrganizationPolicy};

/// La foto di un'organizzazione (il file nel corpo); sostituisce la precedente. Permesso `person.write`.
#[utoipa::path(put, path = "/organizations/{organization}/photo", tag = "persons", params(("organization" = Uuid, Path)),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`image.invalid`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    organization: models::Organization,
    body: Bytes,
) -> laravel::Result<NoContent> {
    current
        .authorize(OrganizationPolicy::update, &organization)
        .await?;
    media::add(
        Collection::OrganizationPhoto,
        organization.id,
        "photo",
        &body,
        None,
        false,
        Some(current.id),
    )
    .await?;
    Ok(NoContent)
}

/// Toglie la foto di un'organizzazione. Permesso `person.write`.
#[utoipa::path(delete, path = "/organizations/{organization}/photo", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    organization: models::Organization,
) -> laravel::Result<NoContent> {
    current
        .authorize(OrganizationPolicy::update, &organization)
        .await?;
    media::clear(Collection::OrganizationPhoto, organization.id).await?;
    Ok(NoContent)
}

/// La foto di un'organizzazione. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/photo", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<u8>, content_type = "image/*"), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    organization: models::Organization,
) -> laravel::Result<Response> {
    current.authorize(OrganizationPolicy::view_any, ()).await?;
    let m = media::first(Collection::OrganizationPhoto, organization.id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(media::serve_image(&m).await?)
}
