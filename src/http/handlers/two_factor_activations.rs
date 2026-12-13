//! L'attivazione della verifica in due passaggi con il primo codice dell'app.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::two_factor::{check_code, load, replace_recovery_codes};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::two_factor::{CodeRequest, RecoveryCodes};

/// Attiva la verifica con il primo codice dell'app; restituisce i codici di recupero.
#[utoipa::path(post, path = "/auth/2fa/activation", tag = "2fa", request_body = CodeRequest, security(("session" = [])),
    responses((status = 200, body = RecoveryCodes),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`"),
              (status = 409, body = ErrorBody, description = "`auth.two_factor_already_enabled`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<Json<RecoveryCodes>> {
    if load(current.id).await?.totp_enabled_at.is_some() {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
    }
    // solo un codice dell'app: i codici di recupero non esistono ancora
    if req.code.trim().len() != 6
        || !check_code(&state, &current.tenant, current.id, &req.code).await?
    {
        return Err(AppError::InvalidCode.into());
    }
    crate::actions::data::two_factor::enable(current.id).await?;
    let codes = replace_recovery_codes(current.id).await?;
    Ok(Json(RecoveryCodes {
        recovery_codes: codes,
    }))
}
