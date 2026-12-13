//! Le query di `http::handlers::person_cards`.

use uuid::Uuid;

use crate::actions::data::cards::{CARD_SELECT, Card};
use crate::sql::Fetch as _;

/// Le tessere di una persona, dalla più recente.
pub async fn list(person: Uuid) -> laravel::Result<Vec<Card>> {
    // SQL: come l'elenco delle tessere (`CARD_SELECT`)
    crate::sql::query_built(&format!(
        "{CARD_SELECT} where c.person_id = $1 order by c.valid_from desc"
    ))
    .bind(person)
    .all()
    .await
}
