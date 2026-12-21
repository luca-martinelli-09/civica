//! L'invio in blocco per email di fatture e note di credito, ognuna col suo PDF e con oggetto e
//! testo proposti, all'email in anagrafica. Chi non ha un'email si salta.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::batch::{self, BatchOutcome};
use crate::actions::document_emails::{DocumentEmailInput, Sendable, draft, send};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FiscalDocumentBulkEmail {
    pub fiscal_document_ids: Vec<Uuid>,
}

/// Invia per email più documenti, col testo proposto e all'email in anagrafica; senza email il
/// documento si salta con `contact.email_invalid`, una bozza con `invoice.invalid`. Permesso
/// `payment.record`.
#[utoipa::path(post, path = "/fiscal-documents/emails", tag = "money", request_body = FiscalDocumentBulkEmail,
    security(("session" = [])),
    responses((status = 200, body = BatchOutcome),
              (status = 400, body = ErrorBody, description = "`bulk.target_empty`, `bulk.too_many`"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(b): Valid<FiscalDocumentBulkEmail>,
) -> laravel::Result<Json<BatchOutcome>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let (state, current) = (&state, &current);
    let out = batch::each(&b.fiscal_document_ids, |id| async move {
        let proposed = draft(Sendable::Fiscal(id)).await?;
        let recipient = proposed.recipient.ok_or(AppError::ContactEmailInvalid)?;
        let input = DocumentEmailInput {
            recipient,
            subject: proposed.subject,
            body: proposed.body,
        };
        send(state, current, Sendable::Fiscal(id), input).await?;
        Ok(())
    })
    .await?;
    Ok(Json(out))
}
