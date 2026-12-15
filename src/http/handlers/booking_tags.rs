//! I tag delle prenotazioni e degli spazi già usati nell'ente, per suggerirli mentre si scrivono.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::booking_lists;
use crate::auth::CurrentAccount;
use crate::models::BookingPolicy;

/// I tag già usati su prenotazioni e spazi, distinti e in ordine. Permesso `payment.record`.
#[utoipa::path(get, path = "/booking-tags", tag = "bookings", security(("session" = [])),
    responses((status = 200, body = Vec<String>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<String>>> {
    current.authorize(BookingPolicy::manage, ()).await?;
    Ok(Json(booking_lists::tags().await?))
}
