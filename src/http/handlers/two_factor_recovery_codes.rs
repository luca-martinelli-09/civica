//! Nuovi codici di recupero della verifica in due passaggi, al posto dei precedenti.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::two_factor::{check_code, load, replace_recovery_codes};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::two_factor::{CodeRequest, RecoveryCodes};

/// Nuovi codici di recupero (i precedenti smettono di valere); serve un codice valido.
#[utoipa::path(post, path = "/auth/2fa/recovery-codes", tag = "2fa", request_body = CodeRequest, security(("session" = [])),
    responses((status = 200, body = RecoveryCodes),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<Json<RecoveryCodes>> {
    if load(current.id).await?.totp_enabled_at.is_none()
        || !check_code(&state, &current.tenant, current.id, &req.code).await?
    {
        return Err(AppError::InvalidCode.into());
    }
    let codes = replace_recovery_codes(current.id).await?;
    Ok(Json(RecoveryCodes {
        recovery_codes: codes,
    }))
}
