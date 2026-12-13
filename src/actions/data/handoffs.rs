//! Le query di `http::handlers::handoffs`.

use crate::sql::Fetch as _;

/// L'email dell'account attivo di un token di passaggio ancora usabile.
pub async fn token_email(token_hash: Vec<u8>) -> laravel::Result<Option<String>> {
    // SQL: token usabile col suo account attivo, scadenza confrontata con l'ora del database
    crate::sql::query(
        "select a.email from auth_token t
         join account a on a.tenant_id = t.tenant_id and a.id = t.account_id
         where t.token_hash = $1 and t.purpose = 'handoff' and t.used_at is null
           and t.expires_at > now() and a.status = 'active'",
    )
    .bind(token_hash)
    .scalar_optional()
    .await
}
