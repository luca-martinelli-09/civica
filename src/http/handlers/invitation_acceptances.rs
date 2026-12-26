//! L'accettazione di un invito: la persona sceglie la password, l'account diventa attivo e si entra subito.

use crate::http::Valid;
use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use laravel::prelude::Inject;
use serde_json::json;

use crate::AppState;
use crate::actions::accounts::{Purpose, check_password, consume, hash_password_blocking};
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::password_reset_confirmations::NewPasswordRequest;
use crate::tenancy::Tenant;

/// Accetta l'invito scegliendo la password: l'account diventa attivo e si entra subito.
#[utoipa::path(post, path = "/auth/invitation/acceptance", tag = "auth", request_body = NewPasswordRequest,
    responses((status = 204, description = "Account attivo, cookie di sessione impostato"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`, `auth.password_too_short`")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    session: laravel::session::Session,
    jar: CookieJar,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(req): Valid<NewPasswordRequest>,
) -> laravel::Result<(CookieJar, StatusCode)> {
    check_password(&req.password)?;
    // prima il token: l'hash costa, e senza un token buono non si calcola
    let account_id = consume(&req.token, Purpose::Invite).await?;
    let hash = hash_password_blocking(req.password).await?;
    let activated = crate::actions::data::account_invitations::activate(account_id, hash).await?;
    if activated == 0 {
        return Err(AppError::TokenInvalid.into());
    }
    events::emit("account.activated", "account", account_id, json!({})).await?;
    // i dati scritti nella registrazione, tenuti da parte fino a qui
    crate::actions::family_signups::apply(&state, tenant.id, &tenant.default_locale, account_id)
        .await?;
    crate::auth::log_in(&auth, &session, account_id).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}
