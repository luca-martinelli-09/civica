//! Rimbalzi e segnalazioni di spam dal provider delle email: gli indirizzi entrano nell'elenco di
//! soppressione della piattaforma.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Inject;
use serde::Serialize;

use crate::AppState;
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
    /// L'identificativo del messaggio dato dal provider all'invio, se lo rimanda.
    #[serde(default)]
    pub provider_ref: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BounceOutcome {
    /// L'indirizzo non riceve più nulla.
    pub suppressed: bool,
    /// Un rimbalzo ha trovato il messaggio (dal riferimento del provider o l'ultimo inviato
    /// all'indirizzo negli ultimi tre giorni), segnato `bounced` nel registro dell'ente.
    pub message_marked: bool,
}

/// Rimbalzi e segnalazioni di spam dal provider delle email (`EMAIL_WEBHOOK_SECRET` nell'intestazione
/// `X-Webhook-Secret`): permanente o spam sospende subito l'indirizzo, tre temporanei anche. Un
/// rimbalzo segna anche il messaggio che non è arrivato.
#[utoipa::path(post, path = "/webhooks/email", tag = "public", request_body = BounceEvent,
    responses((status = 200, body = BounceOutcome), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    headers: HeaderMap,
    Valid(e): Valid<BounceEvent>,
) -> laravel::Result<Json<BounceOutcome>> {
    let secret = state
        .email_webhook_secret
        .clone()
        .ok_or(AppError::NotFound)?;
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
    let message_marked = e.kind != "complaint"
        && crate::actions::sent_emails::mark_bounced(
            &e.email,
            e.provider_ref.as_deref().filter(|r| !r.is_empty()),
            &format!("{}: {}", e.kind, e.reason.as_deref().unwrap_or("")),
        )
        .await?;
    Ok(Json(BounceOutcome {
        suppressed,
        message_marked,
    }))
}
