use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Una passkey di un account: la credenziale pubblica serializzata da webauthn-rs.
#[model(table = "account_passkey")]
pub struct AccountPasskey {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub account_id: Uuid,
    pub credential_id: Vec<u8>,
    pub credential: serde_json::Value,
    pub name: String,
    #[default]
    pub created_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
}

/// Lo stato di una cerimonia WebAuthn in corso (5 minuti, scadenza del database).
#[model(table = "webauthn_challenge")]
pub struct WebauthnChallenge {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub account_id: Option<Uuid>,
    pub purpose: String,
    pub state: serde_json::Value,
    #[default]
    pub expires_at: Timestamp,
}
