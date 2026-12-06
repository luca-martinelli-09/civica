//! I webhook dell'ente: la configurazione, le ultime consegne e la prova. Le consegne le prepara il
//! database e le invia il worker (`actions::webhooks`).

use crate::http::Valid;
use laravel::db;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use chrono::{DateTime, Utc};

use crate::actions::webhooks::{CATALOG, check_target};
use crate::auth::{CurrentAccount, new_token};
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, WebhookPolicy};
use crate::sql::Fetch as _;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::WebhookInvalid(why.into())
}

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

#[derive(Serialize, utoipa::ToSchema)]
pub struct Webhooks {
    pub subscriptions: Vec<WebhookSubscription>,
    pub deliveries: Vec<WebhookDelivery>,
    pub catalog: Vec<String>,
}

/// I webhook, le ultime consegne e il catalogo degli eventi. Permesso `webhook.manage`.
#[utoipa::path(get, path = "/webhooks", tag = "webhooks", security(("session" = [])),
    responses((status = 200, body = Webhooks)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Webhooks>> {
    current.authorize(WebhookPolicy::manage, ()).await?;
    let subscriptions = db::table("webhook_subscription")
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
        .await?;
    // SQL: il nome del webhook da un'altra tabella, date del contratto
    let deliveries = crate::sql::query(
        "select d.id, d.subscription_id, s.name as subscription_name, d.event_type, d.scheduled_at, d.status,
                d.attempts, d.response_code, d.duration_ms, d.error, d.delivered_at
         from webhook_delivery d join webhook_subscription s on s.tenant_id = d.tenant_id and s.id = d.subscription_id
         order by d.scheduled_at desc limit 50",
    ).all()
    .await?;
    Ok(Json(Webhooks {
        subscriptions,
        deliveries,
        catalog: CATALOG.iter().map(|c| (*c).to_owned()).collect(),
    }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct WebhookInput {
    pub name: String,
    pub event_type: String,
    /// `start` o `end`, solo per `booking.time`.
    pub anchor: Option<String>,
    #[serde(default)]
    pub offset_minutes: i32,
    #[schema(value_type = Object)]
    #[serde(default = "empty")]
    pub filters: Value,
    pub url: String,
    #[serde(default = "an_hour")]
    pub max_delay_minutes: i32,
    #[serde(default = "yes")]
    pub active: bool,
}

fn empty() -> Value {
    json!({})
}
fn an_hour() -> i32 {
    60
}
fn yes() -> bool {
    true
}

fn check(w: &WebhookInput) -> Result<(), AppError> {
    if w.name.trim().is_empty() || !CATALOG.contains(&w.event_type.as_str()) {
        return Err(invalid("nome ed evento"));
    }
    if (w.event_type == "booking.time") != w.anchor.is_some()
        || w.anchor
            .as_deref()
            .is_some_and(|a| a != "start" && a != "end")
    {
        return Err(invalid("l'evento a tempo vuole inizio o fine"));
    }
    if !w.filters.is_object() || w.max_delay_minutes <= 0 {
        return Err(invalid("filtri e ritardo massimo"));
    }
    let url = reqwest::Url::parse(&w.url).map_err(|_| invalid("indirizzo"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(invalid("indirizzo http o https"));
    }
    Ok(())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CreatedWebhook {
    pub id: Uuid,
    /// Il segreto per verificare la firma: si mostra solo ora.
    pub secret: String,
}

/// Un nuovo webhook, con il suo segreto di firma. Permesso `webhook.manage`.
#[utoipa::path(post, path = "/webhooks", tag = "webhooks", request_body = WebhookInput, security(("session" = [])),
    responses((status = 201, body = CreatedWebhook), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(w): Valid<WebhookInput>,
) -> laravel::Result<Created<CreatedWebhook>> {
    check(&w)?;
    check_target(&w.url).await.map_err(invalid)?;
    let secret = format!("whsec_{}", new_token());
    current.authorize(WebhookPolicy::manage, ()).await?;
    let id = create!(models::WebhookSubscription {
        name: w.name.trim(),
        event_type: &w.event_type,
        anchor: w.anchor.clone(),
        offset_minutes: w.offset_minutes,
        filters: w.filters.clone(),
        url: &w.url,
        secret: &secret,
        max_delay_minutes: w.max_delay_minutes,
        active: w.active,
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok(Created(CreatedWebhook { id, secret }))
}

/// Modifica un webhook (il segreto resta). Permesso `webhook.manage`.
#[utoipa::path(put, path = "/webhooks/{webhook}", tag = "webhooks", params(("webhook" = Uuid, Path)),
    request_body = WebhookInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(w): Valid<WebhookInput>,
) -> laravel::Result<NoContent> {
    check(&w)?;
    check_target(&w.url).await.map_err(invalid)?;
    current.authorize(WebhookPolicy::manage, ()).await?;
    let this = models::WebhookSubscription::query().filter(models::WebhookSubscription::id.eq(id));
    let done = update!(this {
        name: w.name.trim(),
        event_type: &w.event_type,
        anchor: w.anchor.clone(),
        offset_minutes: w.offset_minutes,
        filters: w.filters.clone(),
        url: &w.url,
        max_delay_minutes: w.max_delay_minutes,
        active: w.active,
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Una consegna di prova, subito. Permesso `webhook.manage`.
#[utoipa::path(post, path = "/webhooks/{webhook}/test", tag = "webhooks", params(("webhook" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = Saved), (status = 404, body = ErrorBody)))]
pub async fn test(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(WebhookPolicy::manage, ()).await?;
    // SQL: `insert … select` con la chiave e l'ora del database
    let delivery: Uuid = crate::sql::query(
        "insert into webhook_delivery (subscription_id, event_key, event_type, scheduled_at, payload)
         select id, 'test-' || uuidv7(), 'webhook.test', now(), jsonb_build_object('test', true)
         from webhook_subscription where id = $1
         returning id",
    )
    .bind(id).scalar_optional()
    .await?
    .ok_or(AppError::NotFound)?;
    // SQL: la funzione del database che segna l'ente da accodare
    crate::sql::query("select webhook_enqueue(d) from webhook_delivery d where d.id = $1")
        .bind(delivery)
        .exec()
        .await?;
    Ok(Created(Saved { id: delivery }))
}
