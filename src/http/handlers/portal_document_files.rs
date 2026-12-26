//! Il file di un documento dal portale: la famiglia carica e legge i documenti propri e dei figli,
//! ma non sostituisce un documento già verificato.

use crate::http::Query;
use axum::body::Bytes;
use axum::response::Response;
use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::document_files::{DocumentRef, document, invalid, load, store};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::document_files::FileQuery;

/// Il documento è di una persona della famiglia di chi accede.
async fn family_document(
    current: &CurrentAccount,
    person: Uuid,
    id: Uuid,
) -> Result<DocumentRef, AppError> {
    crate::actions::portal::visible(current.person_id, person).await?;
    let doc = document(id).await?;
    if doc.person_id != person || doc.portal_hidden {
        return Err(AppError::NotFound);
    }
    Ok(doc)
}

/// Dal portale: carica il file di un documento proprio o di un figlio, finché non è verificato.
#[utoipa::path(put, path = "/portal/people/{person}/documents/{document}/file", tag = "portal",
    params(("person" = Uuid, Path), ("document" = Uuid, Path), FileQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`document.file_invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params((person, id)): Params<(Uuid, Uuid)>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> laravel::Result<NoContent> {
    crate::actions::portal::editable(current.person_id, person).await?;
    // bloccato: chi lo verifica intanto aspetta, e non approva un file che sta cambiando
    laravel::db::table("person_document")
        .filter(laravel::db::col("id").eq(id))
        .lock_for_update()
        .value::<Uuid>("id")
        .await?;
    let doc = family_document(&current, person, id).await?;
    if doc.status == "verified" {
        return Err(invalid("documento già verificato: per cambiarlo registrane uno nuovo").into());
    }
    if doc.has_link {
        return Err(AppError::FileOrLink.into());
    }
    store(&current, id, doc.special, &q.name, &body).await?;
    Ok(NoContent)
}

/// Dal portale: il file di un documento proprio o di un figlio.
#[utoipa::path(get, path = "/portal/people/{person}/documents/{document}/file", tag = "portal",
    params(("person" = Uuid, Path), ("document" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params((person, id)): Params<(Uuid, Uuid)>,
) -> laravel::Result<Response> {
    let doc = family_document(&current, person, id).await?;
    let res = load(&current, id, person, doc.special).await?;
    Ok(res)
}
