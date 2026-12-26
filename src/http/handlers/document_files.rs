//! Il file di un documento della persona dal back-office: si carica e si legge con i permessi della
//! persona (e `health_data.read` per i documenti particolari). Le regole dei file sono in
//! `actions::document_files`.

use crate::http::Query;
use axum::body::Bytes;
use axum::response::Response;
use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::document_files::{document, load, store};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PersonDocumentPolicy;
use crate::permissions::{HEALTH_DATA_READ, PERSON_WRITE};
use laravel::prelude::Authorizable as _;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FileQuery {
    /// Nome del file, come l'ha scelto chi carica.
    pub name: String,
}

/// Carica il file di un documento (il file nel corpo). Permesso `person.write`.
#[utoipa::path(put, path = "/documents/{document}/file", tag = "persons", params(("document" = Uuid, Path), FileQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`document.file_invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> laravel::Result<NoContent> {
    current.require(PERSON_WRITE).await?;
    let doc = document(id).await?;
    if doc.has_link {
        return Err(AppError::FileOrLink.into());
    }
    let replaces =
        crate::actions::media::first(crate::actions::media::Collection::DocumentFile, id)
            .await?
            .is_some();
    if replaces && doc.special {
        // si carica senza leggere, ma non si sostituisce ciò che non si può vedere
        current.require(HEALTH_DATA_READ).await?;
    }
    if replaces && doc.status == "verified" {
        // era verificato il file di prima
        crate::models::PersonDocument::query()
            .filter(crate::models::PersonDocument::id.eq(id))
            .update_values(laravel::db::values! {
                status: "uploaded",
                verified_by_account_id: None::<Uuid>,
                verified_at: None::<laravel::time::Timestamp>,
            })
            .await?;
    }
    store(&current, id, doc.special, &q.name, &body).await?;
    Ok(NoContent)
}

/// Il file di un documento, da vedere nel browser. Permesso `person.read` (e `health_data.read`
/// per i documenti particolari, con la lettura nell'audit).
#[utoipa::path(get, path = "/documents/{document}/file", tag = "persons", params(("document" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    current
        .authorize(PersonDocumentPolicy::view_any, ())
        .await?;
    let doc = document(id).await?;
    if doc.special {
        current.require(HEALTH_DATA_READ).await?;
    }
    let res = load(&current, id, doc.person_id, doc.special).await?;
    Ok(res)
}
