//! Le query di `http::handlers::national_holidays`.

use crate::sql::Fetch as _;

/// Aggiunge una festività di un giorno se quel giorno non ne ha già una; dice quante righe ha
/// aggiunto (0 o 1).
pub async fn add_if_free(day: chrono::NaiveDate, name: &str) -> laravel::Result<u64> {
    // SQL: `insert … where not exists` in una sola istruzione (leggere e poi scrivere darebbe doppioni)
    crate::sql::query(
        "insert into holiday (starts_on, ends_on, name) select $1, $1, $2
         where not exists (select 1 from holiday where $1 between starts_on and ends_on)",
    )
    .bind(day)
    .bind(name)
    .exec()
    .await
}
