//! Le query di `http::handlers::account_email_changes`.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// L'email di accesso dell'account.
pub async fn email_of(account_id: Uuid) -> laravel::Result<Option<String>> {
    db::table("account")
        .filter(col("id").eq(account_id))
        .value("email")
        .await
}

/// Consuma il token di cambio email: l'account e la nuova email, se il token vale.
pub async fn consume_token(token_hash: Vec<u8>) -> laravel::Result<Option<(Uuid, String)>> {
    // SQL: `update … returning`: il token si consuma nella stessa istruzione che lo cerca
    crate::sql::query(
        "update auth_token set used_at = now()
         where token_hash = $1 and purpose = 'email_change' and used_at is null and expires_at > now()
         returning account_id, email",
    )
    .bind(token_hash)
    .optional()
    .await
}

/// L'autore delle scritture seguenti, per l'audit.
pub async fn act_as(account_id: Uuid) -> laravel::Result<()> {
    // SQL: `set_config` dell'autore per l'audit
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account_id.to_string())
        .exec()
        .await?;
    Ok(())
}

/// Cambia l'email di accesso di un account attivo: le righe cambiate.
pub async fn set_email(account_id: Uuid, email: &str) -> laravel::Result<u64> {
    db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("active"))
        .update(values! { email: email, email_verified_at: db::raw!("now()") })
        .await
}

/// L'email è già di un altro account dell'ente.
pub async fn taken(email: &str, account_id: Uuid) -> laravel::Result<bool> {
    db::table("account")
        .filter(db::raw!("lower(email) = lower({email})") & col("id").ne(account_id))
        .exists()
        .await
}
