//! Lo stato di un operatore: disattivato (con le sessioni chiuse) o riattivato.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::actions::console::{locked, record};
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OperatorStatusInput {
    pub active: bool,
}

/// Disattiva (chiudendo le sue sessioni) o riattiva un operatore; non sé stesso.
#[utoipa::path(post, path = "/platform/operators/{operator}/status", tag = "platform",
    params(("operator" = Uuid, Path)), request_body = OperatorStatusInput,
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.self`")))]
pub async fn store(
    operator: Operator,
    Params(id): Params<Uuid>,
    Valid(s): Valid<OperatorStatusInput>,
) -> laravel::Result<NoContent> {
    if id == operator.id {
        return Err(AppError::ConsoleSelf.into());
    }
    locked(&operator, async || {
        if !crate::actions::data::platform_operators::set_active(id, s.active).await? {
            return Err(AppError::NotFound);
        }
        let closed = if s.active {
            0
        } else {
            crate::actions::data::platform_operators::close_sessions(id).await?
        };
        let action = if s.active {
            "operator.activate"
        } else {
            "operator.deactivate"
        };
        record(
            &operator,
            action,
            Some(("operator", id)),
            json!({ "sessions_closed": closed }),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}
