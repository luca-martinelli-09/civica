//! Gli orari di un giorno di uno spazio aperto a tutti, senza accesso.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::bookings::{DayQuery, Slot, slots_of};
use crate::error::ErrorBody;
use crate::http::handlers::public_bookings::open_to_all;
use crate::tenancy::Tenant;

/// Orari di un giorno di uno spazio aperto a tutti, col prezzo di chi non è socio. Senza accesso.
#[utoipa::path(get, path = "/public/spaces/{space}/slots", tag = "bookings", params(("space" = Uuid, Path), DayQuery),
    responses((status = 200, body = Vec<Slot>), (status = 404, body = ErrorBody)))]
pub async fn index(
    _tenant: Tenant,
    Params(space): Params<Uuid>,
    Query(q): Query<DayQuery>,
) -> laravel::Result<Json<Vec<Slot>>> {
    open_to_all(space).await?;
    let list = slots_of(space, &q, false, true, false).await?;
    Ok(Json(list))
}
