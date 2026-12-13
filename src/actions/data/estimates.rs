//! Le query di `http::handlers::estimates`.

use uuid::Uuid;

use crate::actions::estimates::{ESTIMATES, Estimate};
use crate::error::AppError;
use crate::sql::Fetch as _;

/// Tutti i preventivi dell'ente, dai più recenti.
pub async fn list() -> laravel::Result<Vec<Estimate>> {
    // SQL: l'elenco dei preventivi
    crate::sql::query_built(&format!(
        "{ESTIMATES} order by x.issued_on desc, x.number desc"
    ))
    .all()
    .await
}

/// Il numero successivo dei preventivi dell'entità nell'anno; un'entità che non c'è è un 404.
pub async fn next_number(legal_entity: Uuid, year: i16) -> Result<i32, AppError> {
    // SQL: il numero successivo della serie da `next_document_number`, un upsert atomico
    crate::sql::query("select next_document_number($1, 'estimate', '', $2)")
        .bind(legal_entity)
        .bind(year)
        .scalar_one()
        .await
        .map_err(|err| match crate::sql::db_error(&err) {
            Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => err.into(),
        })
}
