//! Invio per email di una fattura o una nota di credito elettronica col PDF allegato (`actions::document_emails`).

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::document_emails::{
    DocumentEmail, DocumentEmailDraft, DocumentEmailInput, Sendable, draft, send,
};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

/// Destinatario (l'email in anagrafica), oggetto e testo proposti per l'invio. Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal-documents/{fiscal_document}/email", tag = "money", params(("fiscal_document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = DocumentEmailDraft), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`invoice.invalid`: è una bozza")))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<DocumentEmailDraft>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    Ok(Json(draft(Sendable::Fiscal(id)).await?))
}

/// Invia il documento col PDF allegato e registra l'invio. Permesso `payment.record`.
#[utoipa::path(post, path = "/fiscal-documents/{fiscal_document}/email", tag = "money", params(("fiscal_document" = Uuid, Path)),
    request_body = DocumentEmailInput, security(("session" = [])),
    responses((status = 201, body = DocumentEmail), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`contact.email_invalid`, `request.invalid`, `invoice.invalid` (bozza)"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<DocumentEmailInput>,
) -> laravel::Result<Created<DocumentEmail>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let sent = send(&state, &current, Sendable::Fiscal(id), input).await?;
    Ok(Created(sent))
}
