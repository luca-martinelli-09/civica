//! Webhook di Stripe per tutti gli account collegati: la firma si verifica sul corpo grezzo, l'ente
//! si ricava dall'account dell'evento e l'esito passa per lo stesso percorso idempotente del
//! provider finto.

use axum::body::Bytes;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Inject;
use serde_json::Value;

use laravel::db::{self, col, values};

use crate::AppState;
use crate::actions::providers::{Event, WebhookOutcome, apply_event};
use crate::actions::stripe::{fee_of, verify};
use crate::error::{AppError, ErrorBody};

/// Webhook di Stripe per tutti gli account collegati (eventi Connect): firma obbligatoria.
#[utoipa::path(post, path = "/webhooks/stripe", tag = "public",
    request_body(content = String, content_type = "application/json"),
    responses((status = 200, body = WebhookOutcome), (status = 400, body = ErrorBody, description = "`auth.token_invalid`: firma non valida"),
              (status = 404, body = ErrorBody, description = "Stripe non configurato")))]
pub async fn store(
    state: Inject<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> laravel::Result<Json<WebhookOutcome>> {
    let stripe = state.stripe.as_deref().ok_or(AppError::NotFound)?;
    let signature = headers
        .get("stripe-signature")
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    if !verify(
        signature,
        &body,
        &stripe.webhook_secret,
        crate::support::time::now_utc().timestamp(),
    ) {
        return Err(AppError::TokenInvalid.into());
    }
    let event: Value = serde_json::from_slice(&body).map_err(|_| AppError::TokenInvalid)?;
    let ignored = || {
        Ok(Json(WebhookOutcome {
            result: "ignored".into(),
        }))
    };
    let account = event["account"].as_str().unwrap_or_default();
    let object = &event["data"]["object"];
    if event["type"] == "account.updated" {
        db::table("platform.stripe_account")
            .filter(col("account_id").eq(account))
            .update(values! {
                charges_enabled: object["charges_enabled"].as_bool().unwrap_or(false),
                updated_at: laravel::now().timestamp(),
            })
            .await?;
        return Ok(Json(WebhookOutcome {
            result: "applied".into(),
        }));
    }
    let kind = match (event["type"].as_str(), object["payment_status"].as_str()) {
        (Some("checkout.session.completed"), Some("paid"))
        | (Some("checkout.session.async_payment_succeeded"), _) => "payment.succeeded",
        (Some("checkout.session.async_payment_failed"), _) => "payment.failed",
        (Some("checkout.session.expired"), _) => "payment.cancelled",
        _ => return ignored(),
    };
    let Some(tenant) = crate::tenancy::by_stripe_account(account).await? else {
        return ignored();
    };
    let origin =
        crate::actions::providers::site_origin(&tenant, &state.base_domain, state.secure_cookies);
    let result = apply_event(
        &tenant,
        &Event {
            provider: "stripe",
            event_id: event["id"].as_str().unwrap_or_default(),
            provider_ref: object["id"].as_str().unwrap_or_default(),
            kind,
            created_at: DateTime::from_timestamp(event["created"].as_i64().unwrap_or_default(), 0)
                .unwrap_or_else(Utc::now),
            fee_cents: match (kind, object["payment_intent"].as_str()) {
                ("payment.succeeded", Some(intent)) => fee_of(stripe, account, intent).await,
                _ => 0,
            },
        },
        &origin,
    )
    .await?;
    Ok(Json(WebhookOutcome {
        result: result.into(),
    }))
}
