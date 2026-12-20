//! «Ritenta»: un'email fallita torna in coda per un nuovo invio, coi tentativi già fatti.

use laravel::db::values;
use laravel::http::NoContent;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::messages::SECRET_PREFIX;
use crate::models::Message;
use crate::permissions::EMAIL_LOG_MANAGE;

/// Rimette in coda un'email fallita, con lo stesso contenuto (i link dell'email restano quelli).
/// Permesso `email_log.manage`.
#[utoipa::path(post, path = "/sent-emails/{message}/retry", tag = "settings", params(("message" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`sent_email.not_resendable`: il link segreto non c'è più"),
              (status = 409, body = ErrorBody, description = "`sent_email.status`: non è fallita")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(EMAIL_LOG_MANAGE).await?;
    let m = Message::find(id)
        .await?
        .filter(|m| m.channel == "email")
        .ok_or(AppError::NotFound)?;
    if m.status != "failed" {
        return Err(AppError::SentEmailStatus.into());
    }
    // un'email col link segreto fallita prima del registro l'ha già perso: ne partirebbe una vuota
    let secret = m
        .payload
        .as_object()
        .is_some_and(|p| p.keys().any(|k| k.starts_with(SECRET_PREFIX)));
    if crate::actions::sent_emails::one_time(&m.template) && !secret {
        return Err(AppError::SentEmailNotResendable.into());
    }
    let done = Message::query()
        .filter(Message::id.eq(id) & Message::status.eq("failed"))
        .update_values(values! {
            status: "queued",
            sent_by_account_id: current.id,
        })
        .await?;
    if done == 0 {
        return Err(AppError::SentEmailStatus.into());
    }
    crate::jobs::SendMessage {
        tenant: m.tenant_id,
        message_id: id,
    }
    .dispatch()
    .await?;
    crate::actions::sent_emails::audit(
        current.id,
        "update",
        id,
        json!({"status": "queued", "retry": true}),
    )
    .await?;
    Ok(NoContent)
}
