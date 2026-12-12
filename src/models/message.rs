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
    /// `queued`, `sent`, `failed`, `bounced`, `cancelled`, `skipped`.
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
    /// Tentativi d'invio fatti, anche quelli ripresi a mano.
    #[default]
    pub attempts: i32,
    pub last_attempt_at: Option<Timestamp>,
    pub cancelled_at: Option<Timestamp>,
    /// Perché non è partito (`skipped`): `suppressed`, `deceased`, `opt_out`.
    pub skip_reason: Option<String>,
    /// Da dove nasce: `booking`, `enrollment`, `fiscal_document`, `estimate`.
    pub source_type: Option<String>,
    pub source_id: Option<Uuid>,
    /// Il messaggio di cui è il rinvio.
    pub resent_from_id: Option<Uuid>,
    /// Chi ha chiesto a mano un nuovo tentativo o il rinvio.
    pub sent_by_account_id: Option<Uuid>,
}
