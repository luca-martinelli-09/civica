//! Rimbalzi e segnalazioni di spam dal provider delle email: gli indirizzi entrano nell'elenco di
//! soppressione della piattaforma.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Valid;
use serde::Serialize;

use crate::auth::token_hash;
use crate::error::{AppError, ErrorBody};
use crate::sql::Fetch as _;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BounceEvent {
    pub email: String,
    /// `permanent`, `temporary`, `complaint`.
    pub kind: String,
    pub reason: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BounceOutcome {
    /// L'indirizzo non riceve più nulla.
    pub suppressed: bool,
}

/// Rimbalzi e segnalazioni di spam dal provider delle email (`EMAIL_WEBHOOK_SECRET` nell'intestazione
/// `X-Webhook-Secret`): permanente o spam sospende subito l'indirizzo, tre temporanei anche.
#[utoipa::path(post, path = "/webhooks/email", tag = "public", request_body = BounceEvent,
    responses((status = 200, body = BounceOutcome), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    headers: HeaderMap,
    Valid(e): Valid<BounceEvent>,
) -> laravel::Result<Json<BounceOutcome>> {
    let secret = std::env::var("EMAIL_WEBHOOK_SECRET").map_err(|_| AppError::NotFound)?;
    let given = headers
        .get("x-webhook-secret")
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    if token_hash(given) != token_hash(&secret) {
        return Err(AppError::TokenInvalid.into());
    }
    if !["permanent", "temporary", "complaint"].contains(&e.kind.as_str()) || !e.email.contains('@')
    {
        return Err(AppError::NotificationInvalid("evento".into()).into());
    }
    // SQL: upsert che somma i rimbalzi temporanei e restituisce l'esito
    let suppressed: bool = crate::sql::query(
        "insert into platform.email_suppression (email, kind, reason, soft_count, suppressed)
         values (lower(trim($1)), $2, $3, case when $2 = 'temporary' then 1 else 0 end, $2 <> 'temporary')
         on conflict (email) do update set
             kind = excluded.kind, reason = excluded.reason, updated_at = now(),
             soft_count = platform.email_suppression.soft_count + excluded.soft_count,
             suppressed = platform.email_suppression.suppressed or excluded.suppressed
                          or platform.email_suppression.soft_count + excluded.soft_count >= 3
         returning suppressed",
    )
    .bind(&e.email)
    .bind(&e.kind)
    .bind(&e.reason).scalar_one()
    .await?;
    Ok(Json(BounceOutcome { suppressed }))
}
