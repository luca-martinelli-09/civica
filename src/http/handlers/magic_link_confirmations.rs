//! La conferma di un link di accesso ricevuto per email: apre la sessione.

use axum_extra::extract::CookieJar;

use crate::actions::accounts::{Purpose, consume};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::magic_links::TokenRequest;
use crate::http::handlers::sessions::{LoginOutcome, SecondStep};
use crate::models::Account;
use crate::tenancy::Tenant;

/// Entra con il link ricevuto per email: apre la sessione.
#[utoipa::path(post, path = "/auth/magic-link/confirmation", tag = "auth", request_body = TokenRequest,
    responses((status = 204, description = "Accesso riuscito, cookie di sessione impostato"),
              (status = 202, body = SecondStep, description = "Link valido: serve il codice della verifica in due passaggi"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn store(
    _tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    session: laravel::session::Session,
    jar: CookieJar,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(req): Valid<TokenRequest>,
) -> laravel::Result<LoginOutcome> {
    let account_id = consume(&req.token, Purpose::MagicLink).await?;
    let active = crate::actions::data::magic_links::verify_email(account_id).await?;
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
    crate::auth::log_in(&auth, &session, account_id).await?;
    Ok(LoginOutcome::Session(jar))
}
