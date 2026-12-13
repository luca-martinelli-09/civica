//! Le query di `http::handlers::portal_loan_requests`.

use uuid::Uuid;

use crate::actions::data::loan_requests::{LoanRequest, REQUESTS};
use crate::sql::Fetch as _;

/// Le richieste di beni delle persone della famiglia, dalla più recente.
pub async fn of_family(locale: &str, family: &[Uuid]) -> laravel::Result<Vec<LoanRequest>> {
    // SQL: persona e categoria dalle loro tabelle, date del contratto
    crate::sql::query_built(&format!(
        "{REQUESTS} where r.person_id = any($2) order by r.created_at desc"
    ))
    .bind(locale)
    .bind(family)
    .all()
    .await
}
