//! Passkey (WebAuthn): accesso senza password, legato al dominio su cui la passkey è stata creata.
//! Le cerimonie, uguali per gli account e per gli operatori della console, e le sfide monouso degli
//! account; gli handler sono in `passkeys`, `passkey_logins` e nei loro `platform_…`.

use axum::http::HeaderMap;
use laravel::db;
use laravel::model::create;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use uuid::Uuid;
use webauthn_rs::prelude::{
    DiscoverableAuthentication, Passkey, PasskeyRegistration, PublicKeyCredential, Url, Webauthn,
    WebauthnBuilder,
};

use crate::AppState;
use crate::error::AppError;
use crate::models::WebauthnChallenge;
use crate::sql::Fetch as _;
use crate::tenancy::{host_name, origin};

/// Relying party del dominio della richiesta: ogni ente (e ogni suo dominio) ha le sue passkey, la
/// console le sue. `name` è quello mostrato dal dispositivo.
pub fn webauthn(headers: &HeaderMap, state: &AppState, name: &str) -> Result<Webauthn, AppError> {
    let origin = origin(headers, state.secure_cookies);
    let url = Url::parse(&origin).map_err(|_| AppError::PasskeyFailed)?;
    let rp_id = host_name(url.host_str().unwrap_or_default());
    WebauthnBuilder::new(&rp_id, &url)
        .and_then(|b| b.rp_name(name).build())
        .map_err(|e| AppError::Internal(format!("WebAuthn: {e}")))
}

pub fn failed<E: std::fmt::Display>(e: E) -> AppError {
    tracing::info!(error = %e, "passkey rifiutata");
    AppError::PasskeyFailed
}

pub fn to_json(value: &impl Serialize) -> Result<Value, AppError> {
    serde_json::to_value(value).map_err(|e| AppError::Internal(e.to_string()))
}

pub fn from_json<T: DeserializeOwned>(value: Value) -> Result<T, AppError> {
    serde_json::from_value(value).map_err(|e| AppError::Internal(e.to_string()))
}

/// Il nome scelto per una passkey, al più 60 caratteri; «Passkey» se è vuoto.
pub fn passkey_name(name: &str) -> String {
    let name: String = name.trim().chars().take(60).collect();
    if name.is_empty() {
        "Passkey".into()
    } else {
        name
    }
}

/// Le opzioni per creare una passkey di `user` e lo stato della cerimonia da conservare.
pub fn start_registration(
    webauthn: &Webauthn,
    user: Uuid,
    email: &str,
    existing: Vec<Vec<u8>>,
) -> Result<(Value, PasskeyRegistration), AppError> {
    let (options, registration) = webauthn
        .start_passkey_registration(user, email, email, Some(existing))
        .map_err(|e| AppError::Internal(format!("WebAuthn: {e}")))?;
    let mut options = to_json(&options)?;
    // passkey individuabile: all'accesso basta scegliere la passkey, senza scrivere l'email
    options["publicKey"]["authenticatorSelection"]["residentKey"] = "required".into();
    options["publicKey"]["authenticatorSelection"]["requireResidentKey"] = true.into();
    Ok((options, registration))
}

/// Le opzioni per accedere con una passkey di questo dominio e lo stato della cerimonia.
pub fn start_login(webauthn: &Webauthn) -> Result<(Value, DiscoverableAuthentication), AppError> {
    let (options, authentication) = webauthn
        .start_discoverable_authentication()
        .map_err(|e| AppError::Internal(format!("WebAuthn: {e}")))?;
    Ok((to_json(&options)?, authentication))
}

/// Controlla la firma con la credenziale salvata; restituisce la credenziale aggiornata (contatore).
pub fn verify_login(
    webauthn: &Webauthn,
    signed: &PublicKeyCredential,
    authentication: DiscoverableAuthentication,
    credential: Value,
) -> Result<Value, AppError> {
    let mut passkey: Passkey = from_json(credential)?;
    let result = webauthn
        .finish_discoverable_authentication_v2(signed, authentication, &passkey)
        .map_err(failed)?;
    passkey.update_credential(&result);
    to_json(&passkey)
}

/// Salva lo stato della cerimonia (e toglie quelle scadute).
pub async fn save_challenge(
    account_id: Option<Uuid>,
    purpose: &str,
    state: &impl Serialize,
) -> Result<Uuid, AppError> {
    WebauthnChallenge::query()
        .filter(db::raw!("expires_at < now()"))
        .delete()
        .await?;
    let state = to_json(state)?;
    Ok(create!(WebauthnChallenge {
        account_id: account_id,
        purpose: purpose,
        state: state,
    })
    .await?
    .id)
}

/// Lo stato della cerimonia, che si consuma: la stessa sfida non vale due volte.
pub async fn take_challenge<T: DeserializeOwned>(
    id: Uuid,
    account_id: Option<Uuid>,
    purpose: &str,
) -> Result<T, AppError> {
    // SQL: `delete … returning`: la sfida si consuma nella stessa istruzione che la legge
    let state: Value = crate::sql::query(
        "delete from webauthn_challenge
         where id = $1 and purpose = $2 and account_id is not distinct from $3 and expires_at > now()
         returning state",
    )
    .bind(id)
    .bind(purpose)
    .bind(account_id).scalar_optional()
    .await?
    .ok_or(AppError::PasskeyFailed)?;
    from_json(state)
}
