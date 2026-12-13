//! Link di accesso via email: valido 15 minuti, una sola volta.

use axum::http::HeaderMap;
use axum_extra::extract::CookieJar;
use laravel::db::{self, col, values};
use laravel::http::NoContent;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::accounts::{Purpose, consume, request_email};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::password_resets::EmailRequest;
use crate::http::handlers::sessions::{LoginOutcome, SecondStep};
use crate::models::Account;
use crate::tenancy::Tenant;

/// Chiede un link di accesso via email (valido 15 minuti, una sola volta).
#[utoipa::path(post, path = "/auth/magic-link", tag = "auth", request_body = EmailRequest,
    responses((status = 204, description = "Richiesta presa in carico (anche se l'email non ha un account)")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(req): Valid<EmailRequest>,
) -> laravel::Result<NoContent> {
    request_email(&state, &tenant, &headers, &req.email, Purpose::MagicLink).await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TokenRequest {
    #[validate(max_length(512).message("auth.token_invalid"))]
    pub token: String,
}

/// Entra con il link ricevuto per email: apre la sessione.
#[utoipa::path(post, path = "/auth/magic-link/confirm", tag = "auth", request_body = TokenRequest,
    responses((status = 204, description = "Accesso riuscito, cookie di sessione impostato"),
              (status = 202, body = SecondStep, description = "Link valido: serve il codice della verifica in due passaggi"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn confirm(
    _tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(req): Valid<TokenRequest>,
) -> laravel::Result<LoginOutcome> {
    let account_id = consume(&req.token, Purpose::MagicLink).await?;
    let active = db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("active"))
        .update(values! { email_verified_at: db::raw!("coalesce(email_verified_at, now())") })
        .await?;
    if active == 0 {
        return Err(AppError::TokenInvalid.into());
    }
    // il link prova solo la casella di posta: con la verifica in due passaggi serve anche il codice
    let two_factor = Account::find_or_fail(account_id)
        .await?
        .totp_enabled_at
        .is_some();
    if two_factor {
        let challenge = crate::actions::two_factor::start_challenge(account_id).await?;
        return Ok(LoginOutcome::SecondStep(SecondStep { challenge }));
    }
    crate::auth::log_in(&auth, account_id).await?;
    Ok(LoginOutcome::Session(jar))
}
