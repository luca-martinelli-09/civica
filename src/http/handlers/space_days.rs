//! I giorni prenotabili di uno spazio, coi posti rimasti, per scegliere la data.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::bookings::{DaysQuery, SpaceDay, days_of};
use crate::auth::CurrentAccount;
use crate::permissions::{PAYMENT_RECORD, has};

/// I giorni con orari che si prenotano adesso, coi posti rimasti: per scegliere la data da un
/// elenco o da un calendario. Basta l'accesso.
#[utoipa::path(get, path = "/spaces/{space}/days", tag = "bookings", params(("space" = Uuid, Path), DaysQuery),
    security(("session" = [])), responses((status = 200, body = Vec<SpaceDay>)))]
pub async fn index(
    current: CurrentAccount,
    Params(space): Params<Uuid>,
    Query(q): Query<DaysQuery>,
) -> laravel::Result<Json<Vec<SpaceDay>>> {
    let office = has(current.id, PAYMENT_RECORD).await?;
    Ok(Json(days_of(space, &q, office).await?))
}
