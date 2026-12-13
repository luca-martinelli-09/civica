//! Le query di `http::handlers::bank_accounts`.

use laravel::db::{self, col};
use uuid::Uuid;

/// I conti attivi delle entità (`id`, `legal_entity_id`, `kind`, `name`), per tipo e nome.
pub async fn active() -> laravel::Result<Vec<(Uuid, Uuid, String, String)>> {
    db::table("cash_account")
        .select(["id", "legal_entity_id", "kind", "name"])
        .filter(col("active").eq(true))
        .order_by("kind")
        .order_by("name")
        .get()
        .await
}
