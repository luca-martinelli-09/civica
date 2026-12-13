//! Le query di `http::handlers::oauth_authorizations`.

use laravel::db::{self, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Il client OAuth registrato con quel `client_id`: id interno, nome e indirizzi di ritorno.
pub async fn client(
    client_id: &str,
) -> laravel::Result<Option<(Uuid, String, crate::sql::Jsonb<Vec<String>>)>> {
    // SQL: legge il jsonb degli indirizzi di ritorno
    crate::sql::query(
        "select id, client_name, redirect_uris from oauth_client where client_id = $1",
    )
    .bind(client_id)
    .optional()
    .await
}

/// Registra il consenso dell'account al client, coi livelli per area; dà l'id del consenso.
pub async fn create_grant(
    client: Uuid,
    account: Uuid,
    scope: &str,
    levels: serde_json::Value,
) -> laravel::Result<Uuid> {
    // SQL: i livelli sono un jsonb, che il query builder non lega
    crate::sql::query(
        "insert into oauth_grant (client_id, account_id, scope, levels) values ($1, $2, $3, $4)
             returning id",
    )
    .bind(client)
    .bind(account)
    .bind(scope)
    .bind(levels)
    .scalar_one()
    .await
}

/// Salva il codice d'autorizzazione (come hash) del consenso, valido `seconds` secondi.
pub async fn insert_code(
    token_hash: Vec<u8>,
    grant: Uuid,
    code_challenge: &str,
    redirect_uri: &str,
    seconds: i32,
) -> laravel::Result<()> {
    db::table("oauth_token")
        .insert(values! {
            token_hash: token_hash,
            grant_id: grant,
            kind: "code",
            code_challenge: code_challenge,
            redirect_uri: redirect_uri,
            expires_at: db::raw!("now() + make_interval(secs => {seconds}::float8)"),
        })
        .await?;
    Ok(())
}
