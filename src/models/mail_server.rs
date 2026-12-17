use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Il server di posta dell'ente col suo mittente; senza, valgono quelli dell'installazione.
#[model(table = "mail_server")]
pub struct MailServer {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub host: String,
    pub port: i32,
    /// `tls`, `starttls` o `none`.
    pub encryption: String,
    pub username: Option<String>,
    /// La password, cifrata con la chiave dell'ente.
    pub secret_enc: Option<Vec<u8>>,
    pub from_address: String,
    pub from_name: String,
    #[default]
    pub created_at: Timestamp,
}
