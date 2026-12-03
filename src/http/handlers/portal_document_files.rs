//! Il file di un documento dal portale: la famiglia carica e legge i documenti propri e dei figli,
//! ma non sostituisce un documento già verificato.

use crate::http::Query;
use axum::body::Bytes;
use axum::response::Response;
use laravel::http::NoContent;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::document_files::{document, invalid, load, store};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::document_files::FileQuery;

/// Il documento è di una persona della famiglia di chi accede.
async fn family_document(
    current: &CurrentAccount,
    person: Uuid,
    id: Uuid,
) -> Result<String, AppError> {
    crate::actions::portal::visible(current.person_id, person).await?;
    let (owner, _, status) = document(id).await?;
    if owner != person {
        return Err(AppError::NotFound);
    }
    Ok(status)
}

/// Dal portale: carica il file di un documento proprio o di un figlio, finché non è verificato.
#[utoipa::path(put, path = "/portal/people/{person}/documents/{document}/file", tag = "portal",
    params(("person" = Uuid, Path), ("document" = Uuid, Path), FileQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`document.file_invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params((person, id)): Params<(Uuid, Uuid)>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> laravel::Result<NoContent> {
    let status = family_document(&current, person, id).await?;
    if status == "verified" {
        return Err(invalid("documento già verificato: per cambiarlo registrane uno nuovo").into());
    }
    let (_, class, _) = document(id).await?;
    store(&state, &current, id, class == "special", &q.name, &body).await?;
    Ok(NoContent)
}

/// Dal portale: il file di un documento proprio o di un figlio.
#[utoipa::path(get, path = "/portal/people/{person}/documents/{document}/file", tag = "portal",
    params(("person" = Uuid, Path), ("document" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params((person, id)): Params<(Uuid, Uuid)>,
) -> laravel::Result<Response> {
    family_document(&current, person, id).await?;
    let res = load(&state, &current, id, person).await?;
    Ok(res)
}
