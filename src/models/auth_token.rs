use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Token monouso di un account (reimpostazione, invito, passaggio fra domini…): si salva solo
/// l'impronta.
#[model(table = "auth_token")]
pub struct AuthToken {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub account_id: Uuid,
    pub purpose: String,
    pub token_hash: Vec<u8>,
    #[default]
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
}
