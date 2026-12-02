use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

/// Comunicazione in uscita, nello storico della persona; la manda il job `SendMessage`.
#[model(table = "message")]
pub struct Message {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Option<Uuid>,
    pub recipient: String,
    /// Prefisso delle chiavi Fluent e nome del modello dell'ente.
    pub template: String,
    pub locale: String,
    pub subject: Option<String>,
    #[default]
    pub payload: Value,
    /// `queued`, `sent`, `failed`, `bounced`.
    #[default]
    pub status: String,
    #[default]
    pub queued_at: Timestamp,
    pub sent_at: Option<Timestamp>,
    pub provider_ref: Option<String>,
    pub error: Option<String>,
    /// `email` (gli altri canali non partono).
    #[default]
    pub channel: String,
}
