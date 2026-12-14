//! Il secondo passaggio dell'accesso dell'operatore (sessione `challenge`): con il codice dell'app
//! o un codice di recupero la sessione diventa `active`.

use crate::http::Valid;
use axum_extra::extract::CookieJar;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::auth::{Client, OperatorSession};
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_sessions::{OperatorMe, OperatorStage, count_attempt};
use crate::http::handlers::platform_two_factor::{check_code, load, promote};
use crate::http::handlers::two_factor::CodeRequest;

/// Secondo passaggio dell'accesso (sessione `challenge`): con il codice dell'app o un codice di
/// recupero la sessione diventa `active`.
#[utoipa::path(post, path = "/platform/2fa/verification", tag = "platform", request_body = CodeRequest,
    responses((status = 200, body = OperatorMe), (status = 401, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`, `auth.token_invalid`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn store(
    state: Inject<AppState>,
    jar: CookieJar,
    client: Client,
    session: OperatorSession,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<(CookieJar, Json<OperatorMe>)> {
    if session.stage != OperatorStage::Challenge.as_str() {
        return Err(AppError::TokenInvalid.into());
    }
    count_attempt(&session.email).await?;
    let (Some(secret_enc), true) = load(session.operator_id).await? else {
        return Err(AppError::TokenInvalid.into());
    };
    if !check_code(
        &state,
        (session.operator_id, &session.email),
        &secret_enc,
        &req.code,
        true,
    )
    .await?
    {
        return Err(AppError::InvalidCode.into());
    }
    let jar = promote(&state, jar, &client, &session).await?;
    Ok((
        jar,
        Json(OperatorMe {
            name: session.name.clone(),
            stage: OperatorStage::Active,
            two_factor: state.operator_two_factor,
        }),
    ))
}
