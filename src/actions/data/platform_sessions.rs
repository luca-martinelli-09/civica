//! Le query di `http::handlers::platform_sessions`.

use laravel::db::{self, col, values};
use uuid::Uuid;

/// Apre una sessione della console per l'operatore, nello stadio dato, valida `minutes` minuti.
pub async fn insert_session(
    operator_id: Uuid,
    token_hash: Vec<u8>,
    stage: &str,
    minutes: i64,
    ip: Option<&str>,
    user_agent: Option<&str>,
) -> laravel::Result<()> {
    db::table("platform.operator_session")
        .insert(values! {
            operator_id: operator_id,
            token_hash: token_hash,
            stage: stage,
            expires_at: db::raw!("now() + make_interval(mins => {minutes}::int)"),
            ip: ip,
            user_agent: user_agent,
        })
        .await?;
    Ok(())
}

/// Segna l'ultimo accesso dell'operatore.
pub async fn touch_last_login(operator_id: Uuid) -> laravel::Result<()> {
    db::table("platform.operator")
        .filter(col("id").eq(operator_id))
        .update(values! { last_login_at: db::raw!("(now() at time zone 'utc')") })
        .await?;
    Ok(())
}

/// L'operatore attivo con quell'email: id, nome, hash della password e se ha la verifica in due
/// passaggi confermata.
pub async fn active_operator(
    email: &str,
) -> laravel::Result<Option<(Uuid, String, Option<String>, bool)>> {
    db::table("platform.operator")
        .select((
            "id",
            "name",
            "password_hash",
            db::raw!("totp_confirmed_at is not null").alias("two_factor"),
        ))
        .filter(db::raw!("email = lower(trim({email}))") & col("active").eq(true))
        .first()
        .await
}

/// Sostituisce l'hash della password dell'operatore (ricalcolato con parametri nuovi), se nel
/// frattempo la password non è cambiata.
pub async fn set_password_hash(operator_id: Uuid, old: &str, hash: String) -> laravel::Result<()> {
    db::table("platform.operator")
        .filter(col("id").eq(operator_id) & col("password_hash").eq(old))
        .update(values! { password_hash: hash })
        .await?;
    Ok(())
}

/// Chiude la sessione della console con quel token.
pub async fn delete_session(token_hash: Vec<u8>) -> laravel::Result<()> {
    db::table("platform.operator_session")
        .filter(col("token_hash").eq(token_hash))
        .delete()
        .await?;
    Ok(())
}
