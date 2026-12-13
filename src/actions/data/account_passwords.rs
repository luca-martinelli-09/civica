//! Le query di `http::handlers::account_passwords`.

use laravel::db::{self, col};
use uuid::Uuid;

/// L'hash della password dell'account, se ne ha una.
pub async fn password_hash(account_id: Uuid) -> laravel::Result<Option<String>> {
    Ok(db::table("account")
        .filter(col("id").eq(account_id))
        .value("password_hash")
        .await?
        .flatten())
}
