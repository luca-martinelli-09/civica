//! Le query di `http::handlers::portal_asset_loans`.

use uuid::Uuid;

use crate::actions::data::asset_loans::{LOANS, Loan};
use crate::models::Enrollment;
use crate::sql::Fetch as _;

/// Le consegne ancora fuori delle persone date, dalla più vecchia.
pub async fn open_of(locale: &str, people: &[Uuid]) -> laravel::Result<Vec<Loan>> {
    // SQL: la stessa lettura dell'elenco (`LOANS`)
    crate::sql::query_built(&format!(
        "select * from ({LOANS}) x where x.person_id = any($3) and x.returned_on is null order by x.starts_on"
    ))
    .bind(locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .bind(people)
    .all()
    .await
}
