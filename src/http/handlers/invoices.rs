//! Fatture elettroniche: emissione e XML FatturaPA. Numerazione, controlli e tracciato in
//! `actions::invoices`.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;

use crate::actions::invoices::{Invoice, InvoiceInput, create};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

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

pub use crate::actions::data::invoices::InvoiceSummary;

/// Tutte le fatture emesse dell'ente e le loro note di credito elettroniche, dalle più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/invoices", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<InvoiceSummary>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<InvoiceSummary>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = crate::actions::data::invoices::list().await?;
    Ok(Json(rows))
}
