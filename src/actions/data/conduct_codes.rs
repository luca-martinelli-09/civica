//! Le query di `http::handlers::conduct_codes`.

use uuid::Uuid;

use crate::actions::safeguarding::ConductCode;
use crate::sql::Fetch as _;

/// Pubblica la versione successiva del codice di condotta dell'entità.
pub async fn create(
    entity: Uuid,
    title: &str,
    body: &str,
    renew_months: Option<i32>,
) -> laravel::Result<ConductCode> {
    // SQL: la versione successiva nella stessa istruzione dell'inserimento
    crate::sql::query(
        "insert into conduct_code (legal_entity_id, version, title, body, renew_months)
         values ($1, coalesce((select max(version) from conduct_code where legal_entity_id = $1), 0) + 1, $2, $3, $4)
         returning id, legal_entity_id, version, title, body, published_on, renew_months",
    )
    .bind(entity)
    .bind(title)
    .bind(body)
    .bind(renew_months)
    .one()
    .await
}
