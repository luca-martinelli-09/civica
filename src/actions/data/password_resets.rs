//! Le query di `http::handlers::password_resets`.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Segna l'account come autore delle scritture della transazione, per l'audit.
pub async fn set_audit_author(account: Uuid) -> laravel::Result<()> {
    // SQL: `set_config` dell'autore per l'audit
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account.to_string())
        .exec()
        .await?;
    Ok(())
}

/// Imposta la nuova password di un account attivo (e verifica l'email); dice se l'ha trovato.
pub async fn set_password(account: Uuid, hash: String) -> laravel::Result<bool> {
    let updated = db::table("account")
        .filter(col("id").eq(account) & col("status").eq("active"))
        .update(values! {
            password_hash: hash,
            email_verified_at: db::raw!("coalesce(email_verified_at, now())"),
        })
        .await?;
    Ok(updated != 0)
}

/// Chiude tutte le sessioni dell'account.
pub async fn delete_sessions(account: Uuid) -> laravel::Result<()> {
    db::table("sessions")
        .filter(col("user_id").eq(account))
        .delete()
        .await?;
    Ok(())
}

/// Revoca le app collegate (consensi OAuth) ancora attive dell'account.
pub async fn revoke_grants(account: Uuid) -> laravel::Result<()> {
    db::table("oauth_grant")
        .filter(col("account_id").eq(account) & col("revoked_at").is_null())
        .update(values! { revoked_at: db::raw!("now()") })
        .await?;
    Ok(())
}

/// Annulla i link mandati per email e non ancora usati (accesso, reimpostazione, cambio dell'email).
pub async fn cancel_tokens(account: Uuid) -> laravel::Result<()> {
    db::table("auth_token")
        .filter(col("account_id").eq(account) & col("used_at").is_null())
        .update(values! { used_at: db::raw!("now()") })
        .await?;
    Ok(())
}

/// Scollega gli accessi con Google e Microsoft: si ricollegano da soli al prossimo accesso con la
/// stessa email.
pub async fn unlink_identities(account: Uuid) -> laravel::Result<()> {
    db::table("account_identity")
        .filter(col("account_id").eq(account))
        .delete()
        .await?;
    Ok(())
}

/// Toglie i tentativi d'accesso falliti con l'email dell'account.
pub async fn clear_login_attempts(account: Uuid) -> laravel::Result<()> {
    let email = db::table("account")
        .select([db::raw!("lower(email)")])
        .filter(col("id").eq(account));
    db::table("login_attempt")
        .filter(col("email").eq(email))
        .delete()
        .await?;
    Ok(())
}
