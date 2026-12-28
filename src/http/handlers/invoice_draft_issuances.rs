//! L'emissione di una fattura in bozza: numero e data con gli stessi controlli della fattura, poi
//! il documento non cambia più.

use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::invoices::Invoice;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

/// Emette la bozza con la data di oggi e il numero successivo, con i controlli e l'XML della
/// fattura; la bozza diventa la fattura (stesso id) e non si modifica più. Permesso `payment.record`.
#[utoipa::path(post, path = "/invoice-drafts/{invoice_draft}/issuance", tag = "money", params(("invoice_draft" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 201, body = Invoice), (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`invoice.issued`: già emessa")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<Invoice>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    Ok(Created(crate::actions::invoices::issue_draft(id).await?))
}
