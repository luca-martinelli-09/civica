//! Il nuovo invito a un operatore che non ha ancora scelto la password.

use axum::http::HeaderMap;
use laravel::http::NoContent;
use laravel::prelude::{Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::console::record;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_operators::send_invite;

/// Manda un nuovo invito a chi non ha ancora scelto la password.
#[utoipa::path(post, path = "/platform/operators/{operator}/invitation", tag = "platform",
    params(("operator" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`console.invalid`: ha già la password")))]
pub async fn store(
    state: Inject<AppState>,
    operator: Operator,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let (name, email, invited) = crate::actions::data::platform_operators::invite_target(id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !invited {
        return Err(AppError::ConsoleInvalid("ha già la password".into()).into());
    }
    crate::sql::savepoint(async || -> Result<(), AppError> {
        send_invite(&state, &headers, id, &name, &email).await?;
        record(
            &operator,
            "operator.reinvite",
            Some(("operator", id)),
            json!({}),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}
