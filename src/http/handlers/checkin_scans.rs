//! Il passaggio di una prenotazione da una lista d'ingresso, fatto dalla segreteria.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::checkin::{ScanResult, scan};
use crate::auth::CurrentAccount;
use crate::permissions::{PAYMENT_RECORD, TICKET_SELL, has};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ScanInput {
    /// Il codice della prenotazione (dal QR o scritto a mano), o il suo link.
    pub code: String,
}

/// Passaggio dalla segreteria. Permesso `payment.record` o `ticket.sell`.
#[utoipa::path(post, path = "/checkin-lists/{checkin_list}/scan", tag = "bookings", params(("checkin_list" = Uuid, Path)),
    request_body = ScanInput, security(("session" = [])), responses((status = 200, body = ScanResult)))]
pub async fn store(
    current: CurrentAccount,
    Params(list): Params<Uuid>,
    Valid(s): Valid<ScanInput>,
) -> laravel::Result<Json<ScanResult>> {
    if !has(current.id, PAYMENT_RECORD).await? {
        current.require(TICKET_SELL).await?;
    }
    let out = scan(list, &s.code, Some(current.id), None).await?;
    Ok(Json(out))
}
