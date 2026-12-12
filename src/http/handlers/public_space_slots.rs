//! Gli orari e i giorni prenotabili di uno spazio aperto a tutti, senza accesso.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::bookings::{DayQuery, DaysQuery, Slot, SpaceDay, days_of, slots_of};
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

/// I giorni con orari che si prenotano adesso in uno spazio aperto a tutti, coi posti rimasti:
/// per scegliere la data da un elenco o da un calendario. Senza accesso.
#[utoipa::path(get, path = "/public/spaces/{space}/days", tag = "bookings", params(("space" = Uuid, Path), DaysQuery),
    responses((status = 200, body = Vec<SpaceDay>), (status = 404, body = ErrorBody)))]
pub async fn days(
    _tenant: Tenant,
    Params(space): Params<Uuid>,
    Query(q): Query<DaysQuery>,
) -> laravel::Result<Json<Vec<SpaceDay>>> {
    open_to_all(space).await?;
    Ok(Json(days_of(space, &q, false).await?))
}
