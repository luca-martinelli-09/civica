//! La disattivazione della verifica in due passaggi, con un codice valido.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::two_factor::{check_code, is_mandatory};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::two_factor::CodeRequest;

/// Disattiva la verifica (non per chi ha un ruolo, se l'ente la chiede); serve un codice valido.
#[utoipa::path(post, path = "/auth/2fa/deactivation", tag = "2fa", request_body = CodeRequest, security(("session" = [])),
    responses((status = 204, description = "Disattivata"),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`"),
              (status = 403, body = ErrorBody, description = "`auth.two_factor_mandatory`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<NoContent> {
    if is_mandatory(&current).await? {
        return Err(AppError::TwoFactorMandatory.into());
    }
    if !check_code(&state, &current.tenant, current.id, &req.code).await? {
        return Err(AppError::InvalidCode.into());
    }
    crate::actions::data::two_factor::disable(current.id).await?;
    Ok(NoContent)
}
