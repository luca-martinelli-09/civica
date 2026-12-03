//! Fatture elettroniche: emissione e XML FatturaPA. Numerazione, controlli e tracciato in
//! `actions::invoices`.

use crate::http::Valid;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::invoices::{Invoice, InvoiceInput, create, fattura_pa};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};

/// Emette una fattura elettronica a un'organizzazione. Permesso `payment.record`.
#[utoipa::path(post, path = "/invoices", tag = "money", request_body = InvoiceInput, security(("session" = [])),
    responses((status = 201, body = Invoice), (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(i): Valid<InvoiceInput>,
) -> laravel::Result<Created<Invoice>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let invoice = create(i).await?;
    Ok(Created(invoice))
}

/// L'XML FatturaPA della fattura, col nome che vuole lo SdI. Permesso `person.read`.
#[utoipa::path(get, path = "/invoices/{invoice}/xml", tag = "money", params(("invoice" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "XML FatturaPA", content_type = "application/xml"), (status = 404, body = ErrorBody)))]
pub async fn xml(current: CurrentAccount, Params(id): Params<Uuid>) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let data = models::FiscalDocument::query()
        .filter(models::FiscalDocument::id.eq(id))
        .filter(models::FiscalDocument::kind.eq("invoice"))
        .first()
        .await?
        .and_then(|d| d.data)
        .ok_or(AppError::NotFound)?;
    let xml = fattura_pa(&data).map_err(AppError::Internal)?;
    let name = format!(
        "IT{}_{}.xml",
        data["issuer"]["tax_code"].as_str().unwrap_or_default(),
        data["invoice"]["progressive"].as_str().unwrap_or_default()
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/xml".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        xml,
    )
        .into_response())
}
