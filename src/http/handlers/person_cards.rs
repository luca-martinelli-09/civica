//! Le tessere di affiliazione di una persona.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::http::handlers::cards::Card;
use crate::models::CardPolicy;

/// Tessere di una persona, dalla più recente. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/cards", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Card>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<Card>>> {
    let person = person.id;
    current.authorize(CardPolicy::view_any, ()).await?;
    let rows = crate::actions::data::person_cards::list(person).await?;
    Ok(Json(rows))
}
