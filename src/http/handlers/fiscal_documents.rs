//! Documenti fiscali emessi: il PDF/A e la riemissione di una ricevuta.

use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::receipts::document_pdf;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;

/// PDF/A di un documento fiscale, ricomposto dalla sua versione del modello e dai suoi dati.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal-documents/{fiscal_document}/pdf", tag = "money", params(("fiscal_document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF/A", content_type = "application/pdf"),
              (status = 404, body = ErrorBody), (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    document_pdf(&state, id).await
}
