//! Una sessione aperta dell'operatore della console, da chiudere (non questa: per questa c'è «Esci»).

use laravel::http::NoContent;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::actions::console::record;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};

/// Chiude una sessione dell'operatore (non questa: per questa c'è «Esci»).
#[utoipa::path(delete, path = "/platform/profile/sessions/{session}", tag = "platform",
    params(("session" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.self`")))]
pub async fn destroy(operator: Operator, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    if id == operator.session_id {
        return Err(AppError::ConsoleSelf.into());
    }
    let done = crate::actions::data::platform_profile::close_session(id, operator.id).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    record(
        &operator,
        "session.revoke",
        Some(("session", id)),
        json!({}),
    )
    .await?;
    Ok(NoContent)
}
