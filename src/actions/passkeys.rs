//! Passkey (WebAuthn): accesso senza password, legato al dominio su cui la passkey è stata creata.
//! Le cerimonie e le loro sfide monouso; gli handler sono in `http::handlers::passkeys` e
//! `passkey_logins`.

use axum::http::HeaderMap;
use laravel::db;
use laravel::model::create;
use serde::Serialize;
use uuid::Uuid;
use webauthn_rs::prelude::{Url, Webauthn, WebauthnBuilder};

use crate::AppState;
use crate::error::AppError;
use crate::models::WebauthnChallenge;
use crate::recovery::origin;
use crate::sql::Fetch as _;
use crate::tenancy::{Tenant, host_name};

/// Relying party del dominio della richiesta: ogni ente (e ogni suo dominio) ha le sue passkey.
pub fn webauthn(
    headers: &HeaderMap,
    state: &AppState,
    tenant: &Tenant,
) -> Result<Webauthn, AppError> {
    let origin = origin(headers, state.secure_cookies);
    let url = Url::parse(&origin).map_err(|_| AppError::PasskeyFailed)?;
    let rp_id = host_name(url.host_str().unwrap_or_default());
    WebauthnBuilder::new(&rp_id, &url)
        .and_then(|b| b.rp_name(&tenant.slug).build())
        .map_err(|e| AppError::Internal(format!("WebAuthn: {e}")))
}

pub fn failed<E: std::fmt::Display>(e: E) -> AppError {
    tracing::info!(error = %e, "passkey rifiutata");
    AppError::PasskeyFailed
}

/// Salva lo stato della cerimonia (e toglie quelle scadute).
pub async fn save_challenge(
    account_id: Option<Uuid>,
    purpose: &str,
    state: impl Serialize,
) -> Result<Uuid, AppError> {
    WebauthnChallenge::query()
        .filter(db::raw!("expires_at < now()"))
        .delete()
        .await?;
    let state = serde_json::to_value(state).map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(create!(WebauthnChallenge {
        account_id: account_id,
        purpose: purpose,
        state: state,
    })
    .await?
    .id)
}

/// Lo stato della cerimonia, che si consuma: la stessa sfida non vale due volte.
pub async fn take_challenge<T: serde::de::DeserializeOwned>(
    id: Uuid,
    account_id: Option<Uuid>,
    purpose: &str,
) -> Result<T, AppError> {
    // SQL: `delete … returning`: la sfida si consuma nella stessa istruzione che la legge
    let state: serde_json::Value = crate::sql::query(
        "delete from webauthn_challenge
         where id = $1 and purpose = $2 and account_id is not distinct from $3 and expires_at > now()
         returning state",
    )
    .bind(id)
    .bind(purpose)
    .bind(account_id).scalar_optional()
    .await?
    .ok_or(AppError::PasskeyFailed)?;
    serde_json::from_value(state).map_err(|e| AppError::Internal(e.to_string()))
}
