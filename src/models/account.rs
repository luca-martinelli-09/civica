use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// L'account di accesso di una persona dell'ente: è l'utente della guardia di sessione di Laravel
/// (`auth.session::<model::Users<Account>>()`), che lo trova con la RLS dell'ente della richiesta.
#[model(table = "account")]
#[derive(Authenticatable)]
pub struct Account {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    pub email: String,
    #[serde(skip)]
    #[column("password_hash")]
    pub password: Option<PasswordHash>,
    pub locale: Option<String>,
    #[default]
    pub status: String,
    pub email_verified_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
    pub last_login_at: Option<Timestamp>,
    pub totp_enabled_at: Option<Timestamp>,
    // il segreto TOTP cifrato con la chiave dell'ente (`crypto`)
    #[serde(skip)]
    pub totp_secret_enc: Option<Vec<u8>>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
}
