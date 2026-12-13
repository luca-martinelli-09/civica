//! Le query di `http::handlers::portal_conduct`.

use uuid::Uuid;

use crate::actions::safeguarding::{ACCEPTED, REQUIRED};
use crate::sql::Fetch as _;

/// Fra le persone date, quelle che devono accettare il codice dell'entità e non l'hanno fatto.
pub async fn due(entity: Uuid, code: Uuid, people: Vec<Uuid>) -> laravel::Result<Vec<Uuid>> {
    // SQL: chi deve accettare (`REQUIRED`) e chi non l'ha fatto (`ACCEPTED`)
    crate::sql::query_built(&format!(
        "select r.person_id from ({REQUIRED}) r where r.person_id = any($3) and not {ACCEPTED}"
    ))
    .bind(entity)
    .bind(code)
    .bind(people)
    .scalar_all()
    .await
}
