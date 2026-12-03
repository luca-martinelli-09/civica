//! Documenti fiscali emessi: il PDF/A e la riemissione di una ricevuta.

use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::HeaderMap;
use axum::response::Response;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::receipts::{CURRENT, Receipt, document_pdf, issue_replacing};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ReissueInput {
    /// Motivo, scritto sulla nota di credito della ricevuta sostituita.
    pub reason: String,
}

/// Riemette una ricevuta ricalcolata (righe, detrazioni, beneficiario) con i dati di oggi: la
/// storna per intero con una nota di credito e ne emette una nuova per lo stesso incasso, che dice
/// quale sostituisce. Solo una ricevuta in vigore e non già stornata, nemmeno in parte. Permessi
/// `payment.record` e `refund.approve`.
#[utoipa::path(post, path = "/fiscal-documents/{fiscal_document}/reissue", tag = "money", params(("fiscal_document" = Uuid, Path)),
    request_body = ReissueInput, security(("session" = [])),
    responses((status = 201, body = Receipt), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`payment.invalid`: già sostituita o stornata")))]
pub async fn reissue(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(r): Valid<ReissueInput>,
) -> laravel::Result<Created<Receipt>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    current.authorize(PaymentPolicy::refund, ()).await?;
    // SQL: lucchetto sulla ricevuta in vigore e non stornata, in una sola lettura
    let (payment, shown, free): (Uuid, String, bool) = crate::sql::query_built(&format!(
        "select d.payment_id, d.year || '/' || lpad(d.number::text, 4, '0'),
                {CURRENT} and not exists (select 1 from fiscal_document n
                                          where n.related_document_id = d.id and n.kind = 'credit_note')
         from fiscal_document d where d.id = $1 and d.kind = 'receipt' and d.payment_id is not null
         for update"
    ))
    .bind(id).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    if !free {
        return Err(AppError::PaymentInvalid("ricevuta già sostituita o stornata".into()).into());
    }
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    crate::actions::fiscal::issue_credit_note(&origin, id, None, &r.reason).await?;
    let receipt = issue_replacing(&current.tenant, payment, &origin, Some((id, shown))).await?;
    Ok(Created(receipt))
}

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
