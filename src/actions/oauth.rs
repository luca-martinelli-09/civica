//! Autorizzazione OAuth 2.1 per il server MCP (`mcp.rs`): ogni ente è il suo authorization server,
//! con issuer il proprio dominio. Qui issuer e token di accesso; gli handler (RFC 8414, 9728,
//! 7591, 6749, 7009 e il consenso) sono in `http::handlers::{oauth, oauth_authorizations,
//! oauth_grants}`.

use axum::http::HeaderMap;
use uuid::Uuid;

use crate::AppState;
use crate::auth::token_hash;
use crate::sql::Fetch as _;
use crate::tenancy::origin;

/// `https://<dominio dell'ente>`: l'issuer, e la base degli indirizzi nei metadati.
pub fn issuer(state: &AppState, headers: &HeaderMap) -> String {
    origin(headers, state.secure_cookies)
}

/// Autorizzazione valida per un token di accesso.
#[derive(Clone, Copy, Debug)]
pub struct Grant {
    pub id: Uuid,
    pub account_id: Uuid,
    pub write: bool,
}

/// L'autorizzazione del token di accesso, se il token è valido e l'account attivo.
pub async fn bearer(token: &str) -> laravel::Result<Option<Grant>> {
    // SQL: `update … from … returning`: token valido, autorizzazione e account attivi in una sola
    // istruzione, che segna anche l'uso
    let row: Option<(Uuid, Uuid, bool)> = crate::sql::query(
        "update oauth_grant g set last_used_at = now()
         from oauth_token t, account a
         where t.token_hash = $1 and t.kind = 'access' and t.expires_at > now()
           and g.tenant_id = t.tenant_id and g.id = t.grant_id and g.revoked_at is null
           and a.tenant_id = g.tenant_id and a.id = g.account_id and a.status = 'active'
         returning g.id, g.account_id, g.scope = 'write'",
    )
    .bind(token_hash(token))
    .optional()
    .await?;
    Ok(row.map(|(id, account_id, write)| Grant {
        id,
        account_id,
        write,
    }))
}
