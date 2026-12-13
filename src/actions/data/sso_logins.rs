//! Le query di `http::handlers::sso_logins`.

use laravel::db::{self, values};
use uuid::Uuid;

use crate::actions::sso::Pending;
use crate::sql::Fetch as _;

/// Salva lo stato di un accesso appena cominciato, dopo aver tolto quelli scaduti.
pub async fn save_state(
    state_hash: Vec<u8>,
    tenant_id: Uuid,
    provider: &str,
    nonce: &str,
    code_verifier: &str,
    return_origin: String,
    next_path: String,
) -> laravel::Result<()> {
    db::table("platform.sso_state")
        .filter(db::raw!("expires_at < now()"))
        .delete()
        .await?;
    db::table("platform.sso_state")
        .insert(values! {
            state_hash: state_hash,
            tenant_id: tenant_id,
            provider: provider,
            nonce: nonce,
            code_verifier: code_verifier,
            return_origin: return_origin,
            next_path: next_path,
        })
        .await?;
    Ok(())
}

/// Consuma lo stato non scaduto dell'accesso, se c'è.
pub async fn take_state(state_hash: Vec<u8>) -> laravel::Result<Option<Pending>> {
    // SQL: `delete … returning`: lo stato si consuma nella stessa istruzione che lo legge
    crate::sql::query(
        "delete from platform.sso_state where state_hash = $1 and expires_at > now()
         returning tenant_id, provider, nonce, code_verifier, return_origin, next_path",
    )
    .bind(state_hash)
    .optional()
    .await
}
