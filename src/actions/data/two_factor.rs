//! Le query di `http::handlers::two_factor`.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// I codici di recupero dell'account ancora da usare.
pub async fn recovery_codes_left(account_id: Uuid) -> laravel::Result<u64> {
    db::table("recovery_code")
        .filter(col("account_id").eq(account_id) & col("used_at").is_null())
        .count()
        .await
}

/// Salva il nuovo segreto cifrato dell'account (non ancora attivo).
pub async fn set_secret(account_id: Uuid, encrypted: Vec<u8>) -> laravel::Result<()> {
    db::table("account")
        .filter(col("id").eq(account_id))
        .update(values! { totp_secret_enc: encrypted, totp_last_step: None::<i64> })
        .await?;
    Ok(())
}

/// Attiva la verifica in due passaggi dell'account.
pub async fn enable(account_id: Uuid) -> laravel::Result<()> {
    db::table("account")
        .filter(col("id").eq(account_id))
        .update(values! { totp_enabled_at: db::raw!("now()") })
        .await?;
    Ok(())
}

/// Disattiva la verifica in due passaggi dell'account e ne toglie i codici di recupero.
pub async fn disable(account_id: Uuid) -> laravel::Result<()> {
    db::table("account")
        .filter(col("id").eq(account_id))
        .update(values! {
            totp_secret_enc: None::<Vec<u8>>,
            totp_enabled_at: None::<laravel::time::Timestamp>,
            totp_last_step: None::<i64>,
        })
        .await?;
    db::table("recovery_code")
        .filter(col("account_id").eq(account_id))
        .delete()
        .await?;
    Ok(())
}

/// Il token del secondo passaggio ancora valido, col suo account attivo: id del token, account ed
/// email in minuscolo.
pub async fn challenge(token_hash: Vec<u8>) -> laravel::Result<Option<(Uuid, Uuid, String)>> {
    // SQL: token valido col suo account attivo, scadenza confrontata con l'ora del database
    crate::sql::query(
        "select t.id, t.account_id, lower(a.email) from auth_token t
         join account a on a.tenant_id = t.tenant_id and a.id = t.account_id
         where t.token_hash = $1 and t.purpose = 'login_2fa' and t.used_at is null and t.expires_at > now()
           and a.status = 'active'",
    )
    .bind(token_hash)
    .optional()
    .await
}

/// Registra un tentativo d'accesso fallito per l'email.
pub async fn record_attempt(email: &str) -> laravel::Result<u64> {
    db::table("login_attempt")
        .insert(values! { email: email })
        .await
}

/// Segna il token come usato; dice quante righe ha toccato (0 se era già usato).
pub async fn consume_token(token_id: Uuid) -> laravel::Result<u64> {
    db::table("auth_token")
        .filter(col("id").eq(token_id) & col("used_at").is_null())
        .update(values! { used_at: db::raw!("now()") })
        .await
}
