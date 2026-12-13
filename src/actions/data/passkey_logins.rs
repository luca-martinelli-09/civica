//! Le query di `http::handlers::passkey_logins`.

use laravel::db::{self, col};
use uuid::Uuid;

/// La passkey (`id`, credenziale salvata) di un account attivo, dall'id della credenziale;
/// `None` se non c'è.
pub async fn find_active(
    credential_id: &[u8],
    account_id: Uuid,
) -> laravel::Result<Option<(Uuid, serde_json::Value)>> {
    db::table("account_passkey as p")
        .join(
            "account as a",
            col("a.tenant_id").eq(col("p.tenant_id")) & col("a.id").eq(col("p.account_id")),
        )
        .select(["p.id", "p.credential"])
        .filter(
            col("p.credential_id").eq(credential_id)
                & col("p.account_id").eq(account_id)
                & col("a.status").eq("active"),
        )
        .first()
        .await
}
