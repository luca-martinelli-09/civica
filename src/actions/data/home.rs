//! Le query di `http::handlers::home`.

use laravel::db::{self, col};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Quanti devono accettare il codice di condotta dell'entità e non l'hanno ancora fatto.
pub async fn conduct_missing(entity: Uuid, code: Uuid) -> laravel::Result<i64> {
    // SQL: chi deve accettare (`REQUIRED`) e chi non l'ha fatto (`ACCEPTED`)
    crate::sql::query_built(&format!(
        "select count(*) from ({}) r where not {}",
        crate::actions::safeguarding::REQUIRED,
        crate::actions::safeguarding::ACCEPTED
    ))
    .bind(entity)
    .bind(code)
    .scalar_one()
    .await
}

/// Quante voci da fare ci sono per il codice del widget (`applications`, `enrollments`,
/// `requests`, `bank`, `claims`, `ibans`); un altro codice non ne ha.
pub async fn pending(code: &str) -> laravel::Result<u64> {
    let query = match code {
        "applications" => db::table("membership_application").filter(col("status").eq("pending")),
        "enrollments" => db::table("enrollment").filter(col("status").eq("pending_approval")),
        "requests" => db::table("document_request").filter(col("status").eq("requested")),
        "bank" => db::table("bank_transaction")
            .filter(col("payment_id").is_null() & col("amount_cents").gt(0)),
        "claims" => db::table("expense_claim").filter(col("status").eq("submitted")),
        "ibans" => db::table("payee_bank_account")
            .filter(col("valid_to").is_null() & col("verified_at").is_null()),
        _ => return Ok(0),
    };
    query.count().await
}

/// Le rate scadute con ancora qualcosa da pagare.
pub async fn overdue() -> laravel::Result<i64> {
    // SQL: le rate aperte col residuo (`actions::dunning::OPEN`)
    crate::sql::query_built(&format!(
        "select count(*) from ({} and i.due_date < (now() at time zone 'Europe/Rome')::date) x where x.left_cents > 0",
        crate::actions::dunning::OPEN
    ))
    .scalar_one()
    .await
}

/// I widget scelti dall'account, se li ha scelti.
pub async fn chosen_widgets(
    account: Uuid,
) -> laravel::Result<Option<crate::sql::Jsonb<Vec<String>>>> {
    // SQL: `home_widgets` è un array jsonb, che i modelli non hanno
    crate::sql::query("select home_widgets from account where id = $1")
        .bind(account)
        .scalar_one()
        .await
}
