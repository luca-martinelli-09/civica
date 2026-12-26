//! La foto di una persona della famiglia dal portale: PNG, JPEG o WebP fino a 512 KB. La carica
//! e la toglie chi accede, per sé e per i figli; chi sta fuori dalla famiglia non esiste.

use axum::body::Bytes;
use axum::response::Response;
use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::actions::portal::{editable, visible};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

/// Dal portale: la foto propria o di un figlio (il file nel corpo); sostituisce la precedente.
#[utoipa::path(put, path = "/portal/people/{person}/photo", tag = "portal", params(("person" = Uuid, Path)),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`image.invalid`"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    body: Bytes,
) -> laravel::Result<NoContent> {
    editable(current.person_id, person).await?;
    media::add(
        Collection::PartyPhoto,
        person,
        "photo",
        &body,
        false,
        Some(current.id),
    )
    .await?;
    Ok(NoContent)
}

/// Dal portale: toglie la foto propria o di un figlio.
#[utoipa::path(delete, path = "/portal/people/{person}/photo", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
) -> laravel::Result<NoContent> {
    editable(current.person_id, person).await?;
    media::clear(Collection::PartyPhoto, person).await?;
    Ok(NoContent)
}

/// Dal portale: la foto propria o di un figlio.
#[utoipa::path(get, path = "/portal/people/{person}/photo", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<u8>, content_type = "image/*"), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
) -> laravel::Result<Response> {
    visible(current.person_id, person).await?;
    let m = media::first(Collection::PartyPhoto, person)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(media::serve_image(&m).await?)
}
