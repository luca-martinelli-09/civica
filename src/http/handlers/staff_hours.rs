//! Ore dello staff in un periodo, dalle occorrenze registrate.

use crate::http::Query;
use laravel::http::Json;

use crate::actions::data::staff_hours::StaffHours;
use crate::actions::register::PeriodQuery;
use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, beyond_own};
use crate::support::time::to_utc;

/// Ore dello staff in un periodo, dalle occorrenze registrate. Chi ha `person.read` vede tutti,
/// gli altri solo le proprie.
#[utoipa::path(get, path = "/staff-hours", tag = "register", params(PeriodQuery),
    security(("session" = [])), responses((status = 200, body = Vec<StaffHours>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<PeriodQuery>,
) -> laravel::Result<Json<Vec<StaffHours>>> {
    let all = beyond_own(current.id, &[PERSON_READ]).await?;
    let rows = crate::actions::data::staff_hours::list(
        to_utc(q.from),
        to_utc(q.to),
        all,
        current.person_id,
    )
    .await?;
    Ok(Json(rows))
}
