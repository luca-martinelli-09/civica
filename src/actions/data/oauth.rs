//! Le query di `http::handlers::oauth`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Registra un client pubblico; restituisce quando.
pub async fn register_client(
    client_id: &str,
    name: &str,
    redirect_uris: &[String],
) -> laravel::Result<DateTime<Utc>> {
    // SQL: `redirect_uris` è un jsonb, che il query builder non lega
    crate::sql::query(
        "insert into oauth_client (client_id, client_name, redirect_uris) values ($1, $2, $3) returning created_at at time zone 'UTC'",
    )
    .bind(client_id)
    .bind(name)
    .bind(serde_json::json!(redirect_uris))
    .scalar_one()
    .await
}

/// Codice o token di aggiornamento salvato, con la sua autorizzazione.
#[derive(sqlx::FromRow)]
pub struct Stored {
    pub used: bool,
    pub alive: bool,
    pub grant_id: Uuid,
    pub scope: String,
    pub client_id: String,
    pub redirect_uri: Option<String>,
    pub code_challenge: Option<String>,
}

/// Il codice o token di aggiornamento con questo hash, bloccato, con la sua autorizzazione.
pub async fn stored(hash: &[u8], kind: &str) -> laravel::Result<Option<Stored>> {
    // SQL: il token bloccato (`for update of t`) con autorizzazione e client: due scambi dello
    // stesso codice non passano entrambi
    crate::sql::query(
        "select t.used_at is not null as used, t.expires_at > now() and g.revoked_at is null as alive,
                g.id as grant_id, g.scope, c.client_id, t.redirect_uri, t.code_challenge
         from oauth_token t
         join oauth_grant g on g.tenant_id = t.tenant_id and g.id = t.grant_id
         join oauth_client c on c.tenant_id = g.tenant_id and c.id = g.client_id
         where t.token_hash = $1 and t.kind = $2
         for update of t",
    )
    .bind(hash)
    .bind(kind)
    .optional()
    .await
}

/// Segna usato il token con questo hash.
pub async fn mark_used(hash: Vec<u8>) -> laravel::Result<()> {
    db::table("oauth_token")
        .filter(col("token_hash").eq(hash))
        .update(values! { used_at: db::raw!("now()") })
        .await?;
    Ok(())
}

/// Toglie i token dell'autorizzazione scaduti da più di un giorno.
pub async fn prune_expired(grant: Uuid) -> laravel::Result<()> {
    db::table("oauth_token")
        .filter(col("grant_id").eq(grant) & db::raw!("expires_at < now() - interval '1 day'"))
        .delete()
        .await?;
    Ok(())
}

/// Salva i token nuovi dell'autorizzazione (gli hash): accesso per `seconds` secondi,
/// aggiornamento per `days` giorni.
pub async fn issue(
    grant: Uuid,
    access: Vec<u8>,
    refresh: Vec<u8>,
    seconds: i32,
    days: i32,
) -> laravel::Result<()> {
    db::table("oauth_token")
        .insert([
            values! {
                token_hash: access,
                grant_id: grant,
                kind: "access",
                expires_at: db::raw!("now() + make_interval(secs => {seconds}::float8)"),
            },
            values! {
                token_hash: refresh,
                grant_id: grant,
                kind: "refresh",
                expires_at: db::raw!("now() + make_interval(days => {days}::int)"),
            },
        ])
        .await?;
    Ok(())
}

/// L'autorizzazione del token di accesso o di aggiornamento con questo hash.
pub async fn grant_of(hash: Vec<u8>) -> laravel::Result<Option<Uuid>> {
    db::table("oauth_token")
        .filter(col("token_hash").eq(hash) & col("kind").is_in(["access", "refresh"]))
        .value("grant_id")
        .await
}
