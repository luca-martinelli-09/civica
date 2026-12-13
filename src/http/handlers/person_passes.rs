//! I titoli d'ingresso (carnet e abbonamenti) di una persona.

use laravel::http::Json;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::{PAYMENT_RECORD, has};

pub use crate::actions::data::person_passes::Pass;

/// I titoli d'ingresso della persona: la segreteria di tutti, gli altri propri e dei figli.
#[utoipa::path(get, path = "/persons/{person}/passes", tag = "bookings", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Pass>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<Pass>>> {
    let person = person.id;
    if person != current.person_id && !has(current.id, PAYMENT_RECORD).await? {
        crate::actions::portal::visible(current.person_id, person).await?;
    }
    let rows =
        crate::actions::data::person_passes::list(person, &current.tenant.default_locale).await?;
    Ok(Json(rows))
}
