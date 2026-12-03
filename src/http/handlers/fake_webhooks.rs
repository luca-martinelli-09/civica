//! Webhook del provider di pagamento finto (sviluppo e test, solo con `FAKE_PAYMENTS=true`).

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::providers::{Event, WebhookOutcome, apply_event};
use crate::error::{AppError, ErrorBody};
use crate::support::time::to_utc;
use crate::tenancy::Tenant;

/// Evento del provider finto, nella forma di quelli veri.
#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FakeEvent {
    /// Identificativo dell'evento: lo stesso evento due volte conta una.
    pub event_id: String,
    pub provider_ref: String,
    /// `payment.succeeded` o `payment.failed`.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub fee_cents: i64,
    #[schema(value_type = DateTime<Utc>)]
    pub created_at: laravel::time::Timestamp,
}

/// Webhook del provider finto: nessun accesso, ma solo con `FAKE_PAYMENTS=true`.
#[utoipa::path(post, path = "/webhooks/fake", tag = "public", request_body = FakeEvent,
    responses((status = 200, body = WebhookOutcome), (status = 404, body = ErrorBody, description = "provider finto spento")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Valid(e): Valid<FakeEvent>,
) -> laravel::Result<Json<WebhookOutcome>> {
    if !state.fake_payments {
        return Err(AppError::NotFound.into());
    }
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let event = Event {
        provider: "fake",
        event_id: &e.event_id,
        provider_ref: &e.provider_ref,
        kind: &e.kind,
        created_at: to_utc(e.created_at),
        fee_cents: e.fee_cents,
    };
    let result = apply_event(&tenant, &event, &origin).await?;
    Ok(Json(WebhookOutcome {
        result: result.into(),
    }))
}
