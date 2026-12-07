//! La foto di una persona: PNG, JPEG o WebP fino a 512 KB, una sola. La carica e la toglie chi scrive
//! l'anagrafica; la vede chi la legge.

use axum::body::Bytes;
use axum::response::Response;
use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;

use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PersonPolicy};

/// La foto di una persona (il file nel corpo); sostituisce la precedente. Permesso `person.write`.
#[utoipa::path(put, path = "/persons/{person}/photo", tag = "persons", params(("person" = Uuid, Path)),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`image.invalid`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    person: models::Person,
    body: Bytes,
) -> laravel::Result<NoContent> {
    current.authorize(PersonPolicy::update, &person).await?;
    media::add(
        Collection::PersonPhoto,
        person.id,
        "photo",
        &body,
        None,
        false,
        Some(current.id),
    )
    .await?;
    Ok(NoContent)
}

/// Toglie la foto di una persona. Permesso `person.write`.
#[utoipa::path(delete, path = "/persons/{person}/photo", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    person: models::Person,
) -> laravel::Result<NoContent> {
    current.authorize(PersonPolicy::update, &person).await?;
    media::clear(Collection::PersonPhoto, person.id).await?;
    Ok(NoContent)
}

/// La foto di una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/photo", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<u8>, content_type = "image/*"), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(current: CurrentAccount, person: models::Person) -> laravel::Result<Response> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let m = media::first(Collection::PersonPhoto, person.id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(media::serve_image(&m).await?)
}
