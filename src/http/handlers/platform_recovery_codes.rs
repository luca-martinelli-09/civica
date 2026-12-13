//! I codici di recupero dell'operatore della console: nuovi, con un codice dell'app, e i vecchi non valgono più.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Inject;
use serde_json::json;

use crate::AppState;
use crate::actions::console::record;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_profile::count_attempt;
use crate::http::handlers::platform_two_factor::{check_code, load, new_codes};
use crate::http::handlers::two_factor::{CodeRequest, RecoveryCodes};

/// Nuovi codici di recupero, con un codice dell'app: i vecchi non valgono più. Mostrati una volta.
#[utoipa::path(post, path = "/platform/profile/recovery-codes", tag = "platform", request_body = CodeRequest,
    responses((status = 200, body = RecoveryCodes),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn store(
    state: Inject<AppState>,
    operator: Operator,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<Json<RecoveryCodes>> {
    count_attempt(&operator).await?;
    let (Some(secret), true) = load(operator.id).await? else {
        return Err(AppError::InvalidCode.into());
    };
    if !check_code(
        &state,
        (operator.id, &operator.email),
        &secret,
        &req.code,
        false,
    )
    .await?
    {
        return Err(AppError::InvalidCode.into());
    }
    let (codes, hashes) = new_codes();
    crate::sql::savepoint(async || -> Result<(), AppError> {
        crate::actions::data::platform_profile::set_recovery_codes(operator.id, &hashes).await?;
        record(
            &operator,
            "profile.recovery_codes",
            Some(("operator", operator.id)),
            json!({}),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(Json(RecoveryCodes {
        recovery_codes: codes,
    }))
}
