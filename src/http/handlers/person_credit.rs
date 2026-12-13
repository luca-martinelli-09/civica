//! Credito della persona verso le entità.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

pub use crate::actions::data::person_credit::Credit;

/// Credito della persona, per entità. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/credit", tag = "money", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Credit>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<Credit>>> {
    let person = person.id;
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = crate::actions::data::person_credit::list(person).await?;
    Ok(Json(rows))
}
