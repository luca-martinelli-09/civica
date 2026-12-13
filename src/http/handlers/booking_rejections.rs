//! Il rifiuto di una prenotazione da parte della segreteria: libera lo spazio e annulla l'addebito.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::bookings::CancelInput;
use crate::models::BookingPolicy;

/// La segreteria rifiuta una prenotazione: libera lo spazio e annulla l'addebito, chi ha
/// prenotato riceve il motivo. Permesso `payment.record`.
#[utoipa::path(post, path = "/bookings/{booking}/rejection", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = CancelInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(c): Valid<CancelInput>,
) -> laravel::Result<NoContent> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let reason = Some(c.reason.trim())
        .filter(|r| !r.is_empty())
        .unwrap_or("Rifiutata");
    crate::booking_flow::close(booking, reason, "rejected").await?;
    Ok(NoContent)
}
