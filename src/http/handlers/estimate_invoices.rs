//! La fattura di un preventivo: lo trasforma in fattura con le stesse righe, una volta sola.

use laravel::http::Created;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::actions::invoices::{Invoice, InvoiceInput, InvoiceLine};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::estimates::invalid;
use crate::models::{self, PaymentPolicy};

/// Trasforma il preventivo in fattura, con le stesse righe e la data di oggi; la fattura resta
/// collegata e il preventivo non cambia più. Permesso `payment.record`.
#[utoipa::path(post, path = "/estimates/{estimate}/invoice", tag = "money", params(("estimate" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 201, body = Invoice),
              (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`): rifiutato, già fatturato, o fattura non valida"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<Invoice>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    // il lucchetto sul preventivo: due clic non fanno due fatture
    let estimate = models::Estimate::query()
        .filter(models::Estimate::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, organization, person, status) = (
        estimate.legal_entity_id,
        estimate.organization_id,
        estimate.person_id,
        estimate.status,
    );
    let lines: Vec<InvoiceLine> = serde_json::from_value(estimate.lines)
        .map_err(|err| AppError::Internal(err.to_string()))?;
    match status.as_str() {
        "invoiced" => return Err(invalid("il preventivo è già diventato una fattura").into()),
        "rejected" => return Err(invalid("il preventivo è stato rifiutato").into()),
        _ => {}
    }
    let invoice = crate::actions::invoices::create(InvoiceInput {
        legal_entity_id: entity,
        party_id: person.or(organization),
        issued_on: None,
        lines,
        tax_regime: None,
    })
    .await?;
    update!(models::Estimate::query().filter(models::Estimate::id.eq(id)) {
        status: "invoiced",
        invoice_id: invoice.id,
    })
    .await?;
    crate::events::emit(
        "estimate.invoiced",
        "estimate",
        id,
        json!({"invoice_id": invoice.id}),
    )
    .await?;
    Ok(Created(invoice))
}
