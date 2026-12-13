//! Liste d'ingresso delle prenotazioni: una lista per ingresso di uno spazio o di un evento. Il
//! passaggio lo fa la segreteria (`payment.record` o `ticket.sell`) oppure un volontario con un
//! codice d'accesso a scadenza (`public_checkin`).

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::models::SpacePolicy;

pub use crate::actions::data::checkin_lists::CheckinList;

/// Tutte le liste d'ingresso degli spazi attivi, per la pagina dell'ingresso. Permesso
/// `person.read`.
#[utoipa::path(get, path = "/checkin-lists", tag = "bookings",
    security(("session" = [])), responses((status = 200, body = Vec<CheckinList>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<CheckinList>>> {
    current.authorize(SpacePolicy::view_any, ()).await?;
    let rows = crate::actions::data::checkin_lists::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}
