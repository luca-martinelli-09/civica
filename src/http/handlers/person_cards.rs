//! Le tessere di affiliazione di una persona.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::http::handlers::cards::{CARD_SELECT, Card};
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
    // SQL: come sopra
    let rows = crate::sql::query_built(&format!(
        "{CARD_SELECT} where c.person_id = $1 order by c.valid_from desc"
    ))
    .bind(person)
    .all()
    .await?;
    Ok(Json(rows))
}
