//! Il PDF di una fattura in bozza, con la scritta «Bozza» e senza numero.

use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;

/// La bozza in PDF, con la scritta «Bozza» e senza numero. Permesso `person.read`.
#[utoipa::path(get, path = "/invoice-drafts/{invoice_draft}/pdf", tag = "money", params(("invoice_draft" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"),
              (status = 404, body = ErrorBody), (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let draft = crate::actions::data::invoice_drafts::find(id).await?;
    let (issuer, recipient, _) =
        crate::actions::invoices::copies(draft.legal_entity_id, Some(draft.party_id)).await?;
    let data =
        json!({"issuer": issuer, "recipient": recipient, "lines": draft.lines, "invoice": {}});
    let bytes = crate::actions::invoices::render_pdf(&state, data).await?;
    let mut res = bytes.into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("inline; filename=\"bozza-fattura.pdf\""),
    );
    Ok(res)
}
