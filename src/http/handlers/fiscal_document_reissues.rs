//! La riemissione di una ricevuta: storno con una nota di credito e una ricevuta nuova.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::receipts::{Receipt, issue_replacing};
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
#[utoipa::path(post, path = "/fiscal-documents/{fiscal_document}/reissues", tag = "money", params(("fiscal_document" = Uuid, Path)),
    request_body = ReissueInput, security(("session" = [])),
    responses((status = 201, body = Receipt), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`payment.invalid`: già sostituita o stornata")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(r): Valid<ReissueInput>,
) -> laravel::Result<Created<Receipt>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    current.authorize(PaymentPolicy::refund, ()).await?;
    let (payment, shown, free) = crate::actions::data::fiscal_documents::lock_receipt(id)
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
