//! Le query di `http::handlers::webhooks`.

use chrono::{DateTime, Utc};
use laravel::db;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct WebhookSubscription {
    pub id: Uuid,
    pub name: String,
    pub event_type: String,
    pub anchor: Option<String>,
    pub offset_minutes: i32,
    #[schema(value_type = Object)]
    pub filters: Value,
    pub url: String,
    pub max_delay_minutes: i32,
    pub active: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct WebhookDelivery {
    pub id: Uuid,
    pub subscription_id: Uuid,
    pub subscription_name: String,
    pub event_type: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub scheduled_at: DateTime<Utc>,
    /// `pending`, `sent`, `failed`, `cancelled`, `skipped`.
    pub status: String,
    pub attempts: i32,
    pub response_code: Option<i32>,
    pub duration_ms: Option<i32>,
    pub error: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub delivered_at: Option<DateTime<Utc>>,
}

/// I webhook dell'ente, per nome.
pub async fn subscriptions() -> laravel::Result<Vec<WebhookSubscription>> {
    db::table("webhook_subscription")
        .select([
            "id",
            "name",
            "event_type",
            "anchor",
            "offset_minutes",
            "filters",
            "url",
            "max_delay_minutes",
            "active",
        ])
        .order_by(db::raw!("lower(name)"))
        .get()
        .await
}

/// Le ultime 50 consegne, dalle più recenti.
pub async fn deliveries() -> laravel::Result<Vec<WebhookDelivery>> {
    // SQL: il nome del webhook da un'altra tabella, date del contratto
    crate::sql::query(
        "select d.id, d.subscription_id, s.name as subscription_name, d.event_type, d.scheduled_at, d.status,
                d.attempts, d.response_code, d.duration_ms, d.error, d.delivered_at
         from webhook_delivery d join webhook_subscription s on s.tenant_id = d.tenant_id and s.id = d.subscription_id
         order by d.scheduled_at desc limit 50",
    )
    .all()
    .await
}

/// Prepara una consegna di prova del webhook; il suo id, `None` se il webhook non c'è.
pub async fn test_delivery(webhook: Uuid) -> laravel::Result<Option<Uuid>> {
    // SQL: `insert … select` con la chiave e l'ora del database
    crate::sql::query(
        "insert into webhook_delivery (subscription_id, event_key, event_type, scheduled_at, payload)
         select id, 'test-' || uuidv7(), 'webhook.test', now(), jsonb_build_object('test', true)
         from webhook_subscription where id = $1
         returning id",
    )
    .bind(webhook)
    .scalar_optional()
    .await
}

/// Segna l'ente da accodare per la consegna.
pub async fn enqueue(delivery: Uuid) -> laravel::Result<()> {
    // SQL: la funzione del database che segna l'ente da accodare
    crate::sql::query("select webhook_enqueue(d) from webhook_delivery d where d.id = $1")
        .bind(delivery)
        .exec()
        .await?;
    Ok(())
}
