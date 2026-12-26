//! L'email di accesso che segue l'email principale: chi accede chiede di usarne una nuova, il link
//! di conferma parte verso di lei e un avviso verso quella di adesso, che resta valida finché il
//! link non si apre. Solo per l'account di chi accede.

use axum::http::HeaderMap;
use laravel::http::NoContent;
use laravel::prelude::Inject;
use serde_json::json;

use crate::AppState;
use crate::actions::accounts::{Purpose, issue_to, notify};
use crate::actions::contacts::clean_value;
use crate::actions::data::account_email_changes as data;
use crate::auth::{CurrentAccount, RecentLogin};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EmailChangeRequest {
    pub email: String,
}

/// Chiede di accedere con un'altra email: il link di conferma (valido 24 ore) va lì, un avviso
/// all'email di adesso. Fino alla conferma si accede con quella di adesso.
#[utoipa::path(post, path = "/me/email-change", tag = "auth", request_body = EmailChangeRequest,
    security(("session" = [])),
    responses((status = 204, description = "Link di conferma inviato"),
              (status = 400, body = ErrorBody, description = "`person.email_invalid`, `auth.email_unchanged`"),
              (status = 409, body = ErrorBody, description = "`auth.email_taken`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    _recent: RecentLogin,
    headers: HeaderMap,
    Valid(req): Valid<EmailChangeRequest>,
) -> laravel::Result<NoContent> {
    let email = clean_value("email", req.email.trim()).map_err(|_| AppError::EmailInvalid)?;
    let mine: String = data::email_of(current.id)
        .await?
        .ok_or(AppError::Unauthenticated)?;
    if mine.eq_ignore_ascii_case(&email) {
        return Err(AppError::EmailUnchanged.into());
    }
    // la risposta dice se l'indirizzo ha un account: non se ne provano tanti
    if crate::guard::hit(&format!("email-change|{}", current.id), 3600).await? > 10 {
        return Err(AppError::TooManyAttempts.into());
    }
    if data::taken(&email, current.id).await? {
        return Err(AppError::EmailTaken.into());
    }

    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let sent = issue_to(
        &current.tenant,
        current.id,
        Purpose::EmailChange,
        &origin,
        Some(&email),
    )
    .await?;
    if !sent {
        return Err(AppError::TooManyAttempts.into());
    }
    notify(
        current.id,
        "account-email-change",
        json!({ "email": email }),
    )
    .await?;
    Ok(NoContent)
}
