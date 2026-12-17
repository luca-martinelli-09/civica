//! L'azzeramento della verifica in due passaggi di un altro operatore.

use laravel::http::NoContent;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::actions::console::record;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};

/// Toglie la verifica in due passaggi e le passkey a un altro operatore (telefono e codici persi) e
/// ne chiude le sessioni: al prossimo accesso la riattiva.
#[utoipa::path(post, path = "/platform/operators/{operator}/2fa-reset", tag = "platform",
    params(("operator" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.self`")))]
pub async fn store(operator: Operator, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    if id == operator.id {
        return Err(AppError::ConsoleSelf.into());
    }
    crate::sql::savepoint(async || -> Result<(), AppError> {
        if !crate::actions::data::platform_operators::clear_two_factor(id).await? {
            return Err(AppError::NotFound);
        }
        crate::actions::data::platform_passkeys::delete_all(id).await?;
        crate::actions::data::platform_operators::close_sessions(id).await?;
        record(
            &operator,
            "operator.reset_2fa",
            Some(("operator", id)),
            json!({}),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}
