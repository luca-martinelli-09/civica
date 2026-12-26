//! La verifica del secondo passaggio dell'accesso: con il codice giusto si apre la sessione.

use crate::http::Valid;
use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::two_factor::check_code;
use crate::auth::token_hash;
use crate::error::{AppError, ErrorBody};
use crate::tenancy::Tenant;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct VerifyRequest {
    /// Ricevuto dal login (risposta 202).
    #[validate(max_length(512).message("auth.token_invalid"))]
    pub challenge: String,
    /// Codice di 6 cifre dell'app, oppure un codice di recupero.
    #[validate(max_length(64).message("auth.invalid_code"))]
    pub code: String,
}

/// Secondo passaggio dell'accesso: con il codice giusto si apre la sessione.
#[utoipa::path(post, path = "/auth/2fa/verification", tag = "2fa", request_body = VerifyRequest,
    responses((status = 204, description = "Accesso riuscito, cookie di sessione impostato"),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`, `auth.token_invalid`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    session: laravel::session::Session,
    jar: CookieJar,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(req): Valid<VerifyRequest>,
) -> laravel::Result<(CookieJar, StatusCode)> {
    let (token_id, account_id, email) =
        crate::actions::data::two_factor::challenge(token_hash(&req.challenge))
            .await?
            .ok_or(AppError::TokenInvalid)?;
    crate::auth::one_login_at_a_time(&email).await?;
    if crate::auth::login_locked(&email).await? {
        return Err(AppError::TooManyAttempts.into());
    }
    if !check_code(&state, &tenant, account_id, &req.code).await? {
        // il tentativo fallito resta anche se la risposta è un errore: fuori dalla richiesta
        crate::tenancy::run(tenant.id, async || {
            crate::actions::data::two_factor::record_attempt(&email).await
        })
        .await?;
        return Err(AppError::InvalidCode.into());
    }
    // il token vale una volta sola: lo consuma chi lo segna per primo
    let used = crate::actions::data::two_factor::consume_token(token_id).await?;
    if used != 1 {
        return Err(AppError::TokenInvalid.into());
    }
    crate::auth::clear_login_failures(&email).await?;
    crate::auth::log_in(&auth, &session, account_id).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}
