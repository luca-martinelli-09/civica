//! L'email di accesso che segue l'email principale: chi accede chiede di usarne una nuova, il link
//! di conferma parte verso di lei e un avviso verso quella di adesso, che resta valida finché il
//! link non si apre. Solo per l'account di chi accede.

use axum::http::HeaderMap;
use laravel::db::{self, col, values};
use laravel::http::NoContent;
use laravel::prelude::Inject;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::accounts::{Purpose, issue_to, notify};
use crate::actions::contacts::clean_value;
use crate::auth::{CurrentAccount, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::magic_links::TokenRequest;
use crate::sql::Fetch as _;
use crate::tenancy::Tenant;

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
    headers: HeaderMap,
    Valid(req): Valid<EmailChangeRequest>,
) -> laravel::Result<NoContent> {
    let email = clean_value("email", req.email.trim()).map_err(|_| AppError::EmailInvalid)?;
    let mine: String = db::table("account")
        .filter(col("id").eq(current.id))
        .value("email")
        .await?
        .ok_or(AppError::Unauthenticated)?;
    if mine.eq_ignore_ascii_case(&email) {
        return Err(AppError::EmailUnchanged.into());
    }
    if taken(&email, current.id).await? {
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

/// Conferma la nuova email di accesso con il link ricevuto lì: da adesso si accede con lei.
#[utoipa::path(post, path = "/auth/email-change/confirm", tag = "auth", request_body = TokenRequest,
    responses((status = 204, description = "Email di accesso cambiata"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`"),
              (status = 409, body = ErrorBody, description = "`auth.email_taken`")))]
pub async fn confirm(
    _tenant: Tenant,
    Valid(req): Valid<TokenRequest>,
) -> laravel::Result<NoContent> {
    // SQL: `update … returning`: il token si consuma nella stessa istruzione che lo cerca
    let (account_id, email): (Uuid, String) = crate::sql::query(
        "update auth_token set used_at = now()
         where token_hash = $1 and purpose = 'email_change' and used_at is null and expires_at > now()
         returning account_id, email",
    )
    .bind(token_hash(&req.token))
    .optional()
    .await?
    .ok_or(AppError::TokenInvalid)?;
    if taken(&email, account_id).await? {
        return Err(AppError::EmailTaken.into());
    }
    // SQL: `set_config` dell'autore per l'audit
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account_id.to_string())
        .exec()
        .await?;
    let updated = db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("active"))
        .update(values! { email: &email, email_verified_at: db::raw!("now()") })
        .await?;
    if updated == 0 {
        return Err(AppError::TokenInvalid.into());
    }
    Ok(NoContent)
}

/// L'email è già di un altro account dell'ente.
async fn taken(email: &str, account_id: Uuid) -> laravel::Result<bool> {
    db::table("account")
        .filter(db::raw!("lower(email) = lower({email})") & col("id").ne(account_id))
        .exists()
        .await
}
