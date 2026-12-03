//! Gli orari di un giorno di uno spazio prenotabile, per chi accede.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::bookings::{DayQuery, Slot, slots_of};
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
