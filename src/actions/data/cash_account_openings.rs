//! Le query di `http::handlers::cash_account_openings`.

use laravel::db::{self, values};
use uuid::Uuid;

/// Scrive (o sostituisce) il saldo d'apertura del conto a quel giorno.
pub async fn upsert(
    account: Uuid,
    opening_on: laravel::time::civil::Date,
    opening_cents: i64,
    set_by: Uuid,
) -> laravel::Result<()> {
    db::table("cash_account_opening")
        .upsert(
            values! {
                cash_account_id: account,
                opening_on: opening_on,
                opening_cents: opening_cents,
                set_by_account_id: set_by,
            },
            ["tenant_id", "cash_account_id", "opening_on"],
            ["opening_cents", "set_by_account_id"],
        )
        .await?;
    Ok(())
}
