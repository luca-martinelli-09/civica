//! Le query di `http::handlers::party_estimates`.

use uuid::Uuid;

use crate::actions::estimates::{ESTIMATES, Estimate};
use crate::sql::Fetch as _;

/// I preventivi a una persona o a un'organizzazione, dai più recenti.
pub async fn list(party: Uuid) -> laravel::Result<Vec<Estimate>> {
    // SQL: come l'elenco dei preventivi, per soggetto
    crate::sql::query_built(&format!(
        "{ESTIMATES} where x.party_id = $1 order by x.issued_on desc, x.number desc"
    ))
    .bind(party)
    .all()
    .await
}
