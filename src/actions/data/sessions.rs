//! Le query di `http::handlers::sessions`.

use laravel::db::{self, col, values};
use uuid::Uuid;

/// L'account con quell'email (senza distinguere maiuscole): id, hash della password e stato.
pub async fn account_by_email(
    email: &str,
) -> laravel::Result<Option<(Uuid, Option<String>, String)>> {
    db::table("account")
        .select(["id", "password_hash", "status"])
        .filter(db::raw!("lower(email) = {email}"))
        .first()
        .await
}

/// Registra un accesso fallito con quell'email.
pub async fn record_failed_login(email: &str) -> laravel::Result<()> {
    db::table("login_attempt")
        .insert(values! { email: email })
        .await?;
    Ok(())
}

/// Sostituisce l'hash della password dell'account (ricalcolato con parametri nuovi).
pub async fn set_password_hash(account: Uuid, hash: String) -> laravel::Result<()> {
    db::table("account")
        .filter(col("id").eq(account))
        .update(values! { password_hash: hash })
        .await?;
    Ok(())
}
