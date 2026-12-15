//! Incassi di una prenotazione.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::payments::{PersonPayment, of_charge};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{Booking, PaymentPolicy};

/// Incassi dell'addebito di chi prenota, anche quelli liberati dall'annullo. Permesso `person.read`.
#[utoipa::path(get, path = "/bookings/{booking}/payments", tag = "money", params(("booking" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<PersonPayment>),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    booking: Booking,
) -> laravel::Result<Json<Vec<PersonPayment>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    Ok(Json(match booking.charge_id {
        Some(charge) => of_charge(charge).await?,
        None => vec![],
    }))
}
