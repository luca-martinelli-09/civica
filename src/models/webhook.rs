use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::WEBHOOK_MANAGE;

/// Webhook dell'ente: un evento (o l'orario di una prenotazione) e l'indirizzo da chiamare.
#[model(table = "webhook_subscription")]
pub struct WebhookSubscription {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub name: String,
    pub event_type: String,
    /// `start` o `end`, solo per `booking.time`.
    pub anchor: Option<String>,
    #[default]
    pub offset_minutes: i32,
    #[default]
    pub filters: Value,
    pub url: String,
    pub secret: String,
    #[default]
    pub max_delay_minutes: i32,
    #[default]
    pub active: bool,
    pub created_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
}

/// Una consegna di un webhook: la prepara il database, la manda il job `DeliverWebhook`.
#[model(table = "webhook_delivery")]
pub struct WebhookDelivery {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub subscription_id: Uuid,
    pub event_key: String,
    pub event_type: String,
    pub scheduled_at: Timestamp,
    /// `pending`, `sent`, `failed`, `cancelled`, `skipped`.
    #[default]
    pub status: String,
    pub payload: Value,
    #[default]
    pub attempts: i32,
    pub response_code: Option<i32>,
    pub duration_ms: Option<i32>,
    pub error: Option<String>,
    pub delivered_at: Option<Timestamp>,
    pub queued_at: Option<Timestamp>,
}

pub struct WebhookPolicy;

#[policy]
impl WebhookPolicy {
    /// Webhook, consegne e prove.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(WEBHOOK_MANAGE).await
    }
}
