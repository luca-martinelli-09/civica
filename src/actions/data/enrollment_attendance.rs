//! Le query di `http::handlers::enrollment_attendance`.

use laravel::db::{self, col};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// La presenza segnata di una persona in una lezione.
#[derive(sqlx::FromRow)]
pub struct Mark {
    pub occurrence_id: Uuid,
    pub status: String,
    pub note: Option<String>,
}

/// Le presenze della persona in quelle lezioni.
pub async fn marks(person: Uuid, occurrences: &[Uuid]) -> laravel::Result<Vec<Mark>> {
    // SQL: le presenze della persona in quelle lezioni (`= any`)
    crate::sql::query(
        "select occurrence_id, status, note from attendance where person_id = $1 and occurrence_id = any($2)",
    )
    .bind(person)
    .bind(occurrences)
    .all()
    .await
}

/// Le lezioni di cui la famiglia ha avvisato l'assenza della persona.
pub async fn notified(person: Uuid) -> laravel::Result<Vec<Uuid>> {
    db::table("absence_notice")
        .filter(col("person_id").eq(person))
        .pluck("occurrence_id")
        .await
}
