//! La decisione in blocco sulle richieste di documento: tutte approvate, o tutte respinte con lo
//! stesso motivo. Le richieste già decise si saltano.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::batch::{self, BatchOutcome};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::document_request_decisions::decide;
use crate::http::handlers::document_requests::invalid;
use crate::models::DocumentRequestPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DocumentRequestBulkDecision {
    pub request_ids: Vec<Uuid>,
    pub approve: bool,
    /// Obbligatorio per respingere: lo stesso per tutte.
    pub reason: Option<String>,
}

/// Approva o respinge in blocco richieste aperte; ognuno riceve la sua email. Le richieste già
/// decise si saltano con `not_found`. Permesso `person.write`.
#[utoipa::path(post, path = "/document-requests/decisions", tag = "documents",
    request_body = DocumentRequestBulkDecision, security(("session" = [])),
    responses((status = 200, body = BatchOutcome),
              (status = 400, body = ErrorBody, description = "`request.invalid` (manca il motivo), `bulk.target_empty`, `bulk.too_many`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(d): Valid<DocumentRequestBulkDecision>,
) -> laravel::Result<Json<BatchOutcome>> {
    let reason = d
        .reason
        .map(|r| r.trim().to_owned())
        .filter(|r| !r.is_empty());
    if !d.approve && reason.is_none() {
        return Err(invalid("serve il motivo").into());
    }
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    current.authorize(DocumentRequestPolicy::update, ()).await?;
    let out = batch::each(&d.request_ids, |id| {
        decide(&current, &origin, id, d.approve, reason.clone())
    })
    .await?;
    Ok(Json(out))
}
