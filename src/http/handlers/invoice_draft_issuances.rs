//! L'emissione di una fattura in bozza: numero e data con gli stessi controlli della fattura, poi
//! il documento non cambia più.

use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::invoices::{Invoice, InvoiceInput, InvoiceLine};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::invoice_drafts::missing;
use crate::models::{self, PaymentPolicy};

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
    // il lucchetto sulla bozza: due clic non fanno due fatture
    let Some(draft) = models::InvoiceDraft::query()
        .filter(models::InvoiceDraft::id.eq(id))
        .lock_for_update()
        .first()
        .await?
    else {
        return Err(missing(id).await.into());
    };
    let lines: Vec<InvoiceLine> = serde_json::from_value(draft.lines.clone())
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let invoice = crate::actions::invoices::issue(
        Some(id),
        InvoiceInput {
            legal_entity_id: draft.legal_entity_id,
            party_id: draft.person_id.or(draft.organization_id),
            issued_on: None,
            lines,
            tax_regime: draft.tax_regime.clone(),
        },
    )
    .await?;
    draft.delete().await?;
    Ok(Created(invoice))
}
