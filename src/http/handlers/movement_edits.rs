//! Correggere e togliere i movimenti della prima nota di ogni origine (vedi
//! `actions::movement_edits`): prima cosa toccano, poi la modifica, con la riga della banca
//! scollegata da sé.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::movement_edits::{self, MovementEdit, MovementImpact};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{LedgerPolicy, PaymentPolicy};

/// Oltre a `ledger.manage`: incassi e commissioni chiedono `payment.record` per la modifica e
/// `payment.void` per toglierli, i rimborsi `refund.approve`.
async fn authorize(
    current: &CurrentAccount,
    source: &str,
    id: Uuid,
    removing: bool,
) -> laravel::Result<()> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    match source {
        "payment" | "payment_fee" if removing => {
            current.authorize(PaymentPolicy::void, ()).await?;
            // con l'incasso spariscono i suoi rimborsi
            if source == "payment"
                && db::table("refund")
                    .filter(col("payment_id").eq(id))
                    .exists()
                    .await?
            {
                current.authorize(PaymentPolicy::refund, ()).await?;
            }
        }
        "payment" | "payment_fee" => current.authorize(PaymentPolicy::record, ()).await?,
        "refund" => current.authorize(PaymentPolicy::refund, ()).await?,
        _ => {}
    }
    Ok(())
}

/// Corregge un movimento: i campi dati, gli altri restano. Se cambiano importo, data, conto o
/// metodo, la riga della banca abbinata si scollega (`bank_booked_on` nella risposta); ricevute e
/// fatture restano come sono; un incasso che scende riapre le rate e ricalcola i soci.
#[utoipa::path(patch, path = "/movements/{source}/{source_id}", tag = "ledger",
    params(("source" = String, Path), ("source_id" = Uuid, Path)),
    request_body = MovementEdit, security(("session" = [])),
    responses((status = 200, body = MovementImpact),
              (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params((source, id)): Params<(String, Uuid)>,
    Valid(e): Valid<MovementEdit>,
) -> laravel::Result<Json<MovementImpact>> {
    authorize(&current, &source, id, false).await?;
    Ok(Json(movement_edits::edit(&source, id, &e).await?))
}

/// Toglie un movimento, scollegando la riga della banca. Un incasso passa ad annullato senza nota
/// di credito (la ricevuta resta: si storna a parte), coi suoi rimborsi; le rate tornano da pagare.
#[utoipa::path(delete, path = "/movements/{source}/{source_id}", tag = "ledger",
    params(("source" = String, Path), ("source_id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = MovementImpact),
              (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params((source, id)): Params<(String, Uuid)>,
) -> laravel::Result<Json<MovementImpact>> {
    authorize(&current, &source, id, true).await?;
    Ok(Json(movement_edits::remove(&source, id, current.id).await?))
}
