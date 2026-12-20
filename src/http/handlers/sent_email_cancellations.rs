//! «Annulla»: un'email ancora in coda non parte più (il lavoro la trova annullata e si ferma).

use laravel::db::{self, values};
use laravel::http::NoContent;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::messages::SECRET_PREFIX;
use crate::models::Message;
use crate::permissions::EMAIL_LOG_MANAGE;

/// Annulla un'email in coda; i suoi segreti (link, allegato) escono dal registro.
/// Permesso `email_log.manage`.
#[utoipa::path(post, path = "/sent-emails/{message}/cancel", tag = "settings", params(("message" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`sent_email.status`: non è più in coda")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(EMAIL_LOG_MANAGE).await?;
    Message::find(id)
        .await?
        .filter(|m| m.channel == "email")
        .ok_or(AppError::NotFound)?;
    // solo se è ancora in coda: un invio partito nel frattempo resta inviato
    let done = Message::query()
        .filter(Message::id.eq(id) & Message::status.eq("queued"))
        .update_values(values! {
            status: "cancelled",
            cancelled_at: db::raw!("now()"),
            sent_by_account_id: current.id,
            payload: db::raw!(
                "(select coalesce(jsonb_object_agg(key, value), jsonb_build_object()) from jsonb_each(payload)
                  where not starts_with(key, {SECRET_PREFIX}))"
            ),
        })
        .await?;
    if done == 0 {
        return Err(AppError::SentEmailStatus.into());
    }
    crate::actions::sent_emails::audit(current.id, "update", id, json!({"status": "cancelled"}))
        .await?;
    Ok(NoContent)
}
