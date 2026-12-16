//! La pagina di un documento emesso, da leggere a schermo.

use axum::response::Response;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::document_templates::{file, issued_page};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// Un documento emesso come pagina HTML, uguale al suo PDF.
/// Permesso `person.read`, o la persona intestataria e la sua famiglia.
#[utoipa::path(get, path = "/issued-documents/{issued_document}/preview", tag = "documents", params(("issued_document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "Pagina HTML", content_type = "text/html"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    let doc = issued_page(&current, id).await?;
    Ok(file(
        doc.html.into_bytes(),
        "text/html; charset=utf-8",
        None,
    )?)
}
