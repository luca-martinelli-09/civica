//! Il riscatto di un token di passaggio fra domini: dopo la conferma apre la sessione qui.

use crate::http::Valid;
use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use laravel::model::update;

use crate::auth::token_hash;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::magic_links::TokenRequest;
use crate::models::AuthToken;
use crate::tenancy::Tenant;

/// Arrivo sul dominio, dopo la conferma: scambia il token con una sessione di questo dominio.
#[utoipa::path(post, path = "/auth/handoff/redemption", tag = "auth", request_body = TokenRequest,
    responses((status = 204, description = "Accesso riuscito, cookie di sessione impostato"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn store(
    _tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    session: laravel::session::Session,
    jar: CookieJar,
    Valid(req): Valid<TokenRequest>,
) -> laravel::Result<(CookieJar, StatusCode)> {
    let hash = token_hash(&req.token);
    let handoff = || {
        AuthToken::query()
            .filter(AuthToken::token_hash.eq(&hash))
            .filter(AuthToken::purpose.eq("handoff"))
    };
    // si segna usato nella stessa istruzione che lo controlla: vale una volta sola
    let usable = handoff()
        .filter(AuthToken::used_at.is_null())
        .filter(AuthToken::expires_at.is_future());
    if update!(usable {
        used_at: laravel::now()
    })
    .await?
        == 0
    {
        return Err(AppError::TokenInvalid.into());
    }
    let account_id = handoff()
        .value(AuthToken::account_id)
        .await?
        .ok_or(AppError::TokenInvalid)?;
    crate::auth::log_in(&auth, &session, account_id).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}
