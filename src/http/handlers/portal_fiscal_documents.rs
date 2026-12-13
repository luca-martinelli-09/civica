//! Ricevute e note di credito della famiglia, in PDF.

use axum::response::Response;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::portal::family;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

/// PDF di una ricevuta o nota di credito della famiglia: pagata da chi accede o su rate della sua
/// famiglia. Basta l'accesso.
#[utoipa::path(get, path = "/portal/documents/{document}/pdf", tag = "portal", params(("document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF/A", content_type = "application/pdf"), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    let people: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let ours = crate::actions::data::portal_fiscal_documents::belongs_to(id, &people).await?;
    if !ours {
        return Err(AppError::NotFound.into());
    }
    Ok(crate::actions::receipts::document_pdf(&state, id).await?)
}
