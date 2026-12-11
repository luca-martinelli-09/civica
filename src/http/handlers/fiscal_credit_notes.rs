//! Note di credito che stornano una ricevuta o una fattura elettronica (TD04), per intero o in parte.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::fiscal::{CreditNote, issue_credit_note};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CreditNoteInput {
    pub reason: String,
    /// Importo da stornare (per una fattura IVA compresa); senza, tutto quanto non è ancora stornato.
    #[serde(default)]
    pub amount_cents: Option<i64>,
    /// Solo per una fattura: le righe da stornare, al posto dell'importo.
    #[serde(default)]
    pub lines: Option<Vec<crate::actions::invoices::InvoiceLine>>,
}

/// Storna una ricevuta o una fattura, per intero o in parte, con una nota di credito; quella di una
/// fattura è elettronica (TD04, sezionale `NC`, XML collegato alla fattura) e non supera quanto
/// resta da stornare. Il denaro non si muove qui: il rimborso o il credito si registrano a parte.
/// Permesso `refund.approve`.
#[utoipa::path(post, path = "/fiscal-documents/{fiscal_document}/credit-note", tag = "money", params(("fiscal_document" = Uuid, Path)),
    request_body = CreditNoteInput, security(("session" = [])),
    responses((status = 201, body = CreditNote), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`payment.invalid`: importo oltre il resto; `invoice.invalid` (con `detail`) per una fattura"),
              (status = 409, body = ErrorBody, description = "`receipt.exists`: già stornata del tutto")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(c): Valid<CreditNoteInput>,
) -> laravel::Result<Created<CreditNote>> {
    current.authorize(PaymentPolicy::refund, ()).await?;
    let invoice = crate::models::FiscalDocument::query()
        .filter(crate::models::FiscalDocument::id.eq(id))
        .filter(crate::models::FiscalDocument::kind.eq("invoice"))
        .exists()
        .await?;
    if invoice {
        let note =
            crate::actions::invoices::credit_note(id, c.amount_cents, c.lines, &c.reason).await?;
        return Ok(Created(note));
    }
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let note = issue_credit_note(&origin, id, c.amount_cents, &c.reason).await?;
    Ok(Created(note))
}
