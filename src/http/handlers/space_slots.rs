//! Gli orari e i giorni prenotabili di uno spazio, per chi accede.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::bookings::{DayQuery, DaysQuery, Slot, SpaceDay, days_of, slots_of};
use crate::auth::CurrentAccount;
use crate::permissions::{PAYMENT_RECORD, has};

/// Orari di un giorno di uno spazio prenotabile, liberi o occupati, col prezzo. Basta l'accesso.
#[utoipa::path(get, path = "/spaces/{space}/slots", tag = "bookings", params(("space" = Uuid, Path), DayQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Slot>)))]
pub async fn index(
    current: CurrentAccount,
    Params(space): Params<Uuid>,
    Query(q): Query<DayQuery>,
) -> laravel::Result<Json<Vec<Slot>>> {
    let member = crate::space_rates::is_member(space, current.person_id).await?;
    let office = has(current.id, PAYMENT_RECORD).await?;
    let list = slots_of(space, &q, member, false, office).await?;
    Ok(Json(list))
}

/// I giorni con orari che si prenotano adesso, coi posti rimasti: per scegliere la data da un
/// elenco o da un calendario. Basta l'accesso.
#[utoipa::path(get, path = "/spaces/{space}/days", tag = "bookings", params(("space" = Uuid, Path), DaysQuery),
    security(("session" = [])), responses((status = 200, body = Vec<SpaceDay>)))]
pub async fn days(
    current: CurrentAccount,
    Params(space): Params<Uuid>,
    Query(q): Query<DaysQuery>,
) -> laravel::Result<Json<Vec<SpaceDay>>> {
    let office = has(current.id, PAYMENT_RECORD).await?;
    Ok(Json(days_of(space, &q, office).await?))
}
