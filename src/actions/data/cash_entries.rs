//! Le query di `http::handlers::cash_entries`.

use laravel::db::{self, col};
use uuid::Uuid;

/// Modifica conto, giorno, importo e descrizione di un movimento a mano; quante righe ha toccato.
pub async fn update(
    id: Uuid,
    cash_account_id: Uuid,
    entry_date: laravel::time::civil::Date,
    amount_cents: i64,
    description: &str,
) -> laravel::Result<u64> {
    db::table("cash_entry")
        .filter(col("id").eq(id))
        .update(laravel::db::values! {
            cash_account_id: cash_account_id,
            entry_date: entry_date,
            amount_cents: amount_cents,
            description: description,
        })
        .await
}
