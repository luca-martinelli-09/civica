//! I webhook dell'ente: la configurazione, le ultime consegne e la prova. Le consegne le prepara il
//! database e le invia il worker (`actions::webhooks`).

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::removals;
use crate::actions::webhooks::{CATALOG, check_target};
use crate::auth::{CurrentAccount, new_token};
use crate::error::{AppError, ErrorBody};
use crate::models::{self, WebhookPolicy};

pub use crate::actions::data::webhooks::{WebhookDelivery, WebhookSubscription};

fn invalid(why: impl Into<String>) -> AppError {
    AppError::WebhookInvalid(why.into())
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
    let subscriptions = crate::actions::data::webhooks::subscriptions().await?;
    let deliveries = crate::actions::data::webhooks::deliveries().await?;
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
    state: laravel::prelude::Inject<crate::AppState>,
    current: CurrentAccount,
    Valid(w): Valid<WebhookInput>,
) -> laravel::Result<Created<CreatedWebhook>> {
    current.authorize(WebhookPolicy::manage, ()).await?;
    check(&w)?;
    check_target(&w.url).await.map_err(invalid)?;
    let secret = format!("whsec_{}", new_token());
    let id = create!(models::WebhookSubscription {
        name: w.name.trim(),
        event_type: &w.event_type,
        anchor: w.anchor.clone(),
        offset_minutes: w.offset_minutes,
        filters: w.filters.clone(),
        url: &w.url,
        secret: crate::actions::webhooks::seal_secret(
            &state.master_key,
            current.tenant.id,
            &secret
        )
        .await?,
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
    current.authorize(WebhookPolicy::manage, ()).await?;
    check(&w)?;
    check_target(&w.url).await.map_err(invalid)?;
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

/// Elimina un webhook, con il registro delle sue consegne. Permesso `webhook.manage`.
#[utoipa::path(delete, path = "/webhooks/{webhook}", tag = "webhooks", params(("webhook" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(WebhookPolicy::manage, ()).await?;
    removals::remove("webhook_subscription", id, "in_use").await?;
    Ok(NoContent)
}
