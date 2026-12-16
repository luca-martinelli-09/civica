//! Il PDF di un documento emesso, ricomposto dalla sua versione del modello e dai suoi dati.

use axum::response::Response;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::document_templates::{file, issued_page};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::pdf;

/// PDF di un documento emesso, ricomposto dalla sua versione del modello e dai suoi dati.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/issued-documents/{issued_document}/pdf", tag = "documents", params(("issued_document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF (la segreteria, o la persona intestataria e la sua famiglia)", content_type = "application/pdf"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    let doc = issued_page(&current, id).await?;
    let bytes = pdf::render(state.pdf_service.as_deref(), doc.html, doc.format, false).await?;
    Ok(file(
        bytes,
        "application/pdf",
        Some(format!("attachment; filename=\"{}.pdf\"", doc.name)),
    )?)
}
