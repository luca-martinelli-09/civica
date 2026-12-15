//! Gli orari per cambiare data a una prenotazione dal link firmato, senza accesso.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Params;

use crate::actions::bookings::{DayQuery, Slot, slots_of};
use crate::error::ErrorBody;
use crate::http::handlers::public_bookings::signed;
use crate::models::Booking;
use crate::tenancy::Tenant;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SignedDay {
    /// La firma del link.
    pub f: String,
    #[param(value_type = NaiveDate)]
    pub day: laravel::time::civil::Date,
}

/// Gli orari del giorno nello spazio della prenotazione, per cambiare data dal link firmato.
/// Senza accesso.
#[utoipa::path(get, path = "/public/bookings/{code}/slots", tag = "bookings", params(("code" = String, Path), SignedDay),
    responses((status = 200, body = Vec<Slot>), (status = 404, body = ErrorBody)))]
pub async fn index(
    tenant: Tenant,
    Params(code): Params<String>,
    Query(q): Query<SignedDay>,
) -> laravel::Result<Json<Vec<Slot>>> {
    let booking = signed(tenant.id, &code, &q.f).await?;
    let b = Booking::find_or_fail(booking).await?;
    let (space, party) = (b.space_id, b.party_size);
    let day = DayQuery {
        day: q.day,
        party: Some(party),
        past: None,
    };
    let list = slots_of(space, &day, false, false, false).await?;
    Ok(Json(list))
}
