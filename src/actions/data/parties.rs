//! Le query di `http::handlers::parties`.

use crate::sql::Fetch as _;

/// I comuni di residenza scritti nelle persone correnti, senza badare alle maiuscole, dal più
/// frequente, al più 500.
pub async fn cities() -> laravel::Result<Vec<(String,)>> {
    // SQL: raggruppa su un'espressione
    crate::sql::query(
        "select min(trim(city)) from person
          where deleted_at is null and merged_into_person_id is null and archived_at is null
            and coalesce(trim(city), '') <> ''
          group by lower(trim(city)) order by count(*) desc, min(trim(city)) limit 500",
    )
    .all()
    .await
}
