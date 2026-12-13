//! La conferma della verifica in due passaggi dell'operatore col primo codice dell'app: la
//! sessione diventa `active` e arrivano i codici di recupero.

use crate::http::Valid;
use axum_extra::extract::CookieJar;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::auth::{Client, OperatorSession};
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_sessions::{OperatorStage, count_attempt};
use crate::http::handlers::platform_two_factor::{check_code, load, new_codes, promote};
use crate::http::handlers::two_factor::{CodeRequest, RecoveryCodes};

/// Conferma la verifica col primo codice dell'app: la sessione diventa `active` e restituisce i
/// codici di recupero, mostrati una volta sola.
#[utoipa::path(post, path = "/platform/2fa/confirmation", tag = "platform", request_body = CodeRequest,
    responses((status = 200, body = RecoveryCodes), (status = 401, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`"),
              (status = 409, body = ErrorBody, description = "`auth.two_factor_already_enabled`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn store(
    state: Inject<AppState>,
    jar: CookieJar,
    client: Client,
    session: OperatorSession,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<(CookieJar, Json<RecoveryCodes>)> {
    let (secret_enc, confirmed) = load(session.operator_id).await?;
    if confirmed || session.stage != OperatorStage::Setup.as_str() {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
    }
    count_attempt(&session.email).await?;
    let Some(secret_enc) = secret_enc else {
        return Err(AppError::InvalidCode.into());
    };
    if !check_code(
        &state,
        (session.operator_id, &session.email),
        &secret_enc,
        &req.code,
        false,
    )
    .await?
    {
        return Err(AppError::InvalidCode.into());
    }
    let (codes, hashes) = new_codes();
    let set =
        crate::actions::data::platform_two_factor::confirm(session.operator_id, &hashes).await?;
    if set != 1 {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
    }
    let jar = promote(&state, jar, &client, &session).await?;
    Ok((
        jar,
        Json(RecoveryCodes {
            recovery_codes: codes,
        }),
    ))
}
