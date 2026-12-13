//! Reimpostazione della password con il link ricevuto per email (valido un'ora, una volta sola).

use axum::http::HeaderMap;
use laravel::db::{self, col, values};
use laravel::http::NoContent;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::accounts::{
    Purpose, check_password, consume, hash_password_blocking, request_email,
};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::models;
use crate::sql::Fetch as _;
use crate::tenancy::Tenant;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EmailRequest {
    #[validate(max_length(254).message("auth.email_too_long"))]
    pub email: String,
}

/// Chiede l'email per reimpostare la password (link valido un'ora).
#[utoipa::path(post, path = "/auth/password-reset", tag = "auth", request_body = EmailRequest,
    responses((status = 204, description = "Richiesta presa in carico (anche se l'email non ha un account)")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(req): Valid<EmailRequest>,
) -> laravel::Result<NoContent> {
    request_email(
        &state,
        &tenant,
        &headers,
        &req.email,
        Purpose::PasswordReset,
    )
    .await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NewPasswordRequest {
    #[validate(max_length(512).message("auth.token_invalid"))]
    pub token: String,
    /// Da 10 a 200 caratteri, al massimo 72 byte.
    #[validate(max_length(200).message("auth.password_too_long"))]
    pub password: String,
}

/// Imposta la nuova password con il token ricevuto per email; chiude tutte le sessioni dell'account.
#[utoipa::path(post, path = "/auth/password-reset/confirm", tag = "auth", request_body = NewPasswordRequest,
    responses((status = 204, description = "Password cambiata: accedere di nuovo"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`, `auth.password_too_short`")))]
pub async fn confirm(
    _tenant: Tenant,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(req): Valid<NewPasswordRequest>,
) -> laravel::Result<NoContent> {
    check_password(&req.password)?;
    let hash = hash_password_blocking(req.password).await?;
    let account_id = consume(&req.token, Purpose::PasswordReset).await?;
    // SQL: `set_config` dell'autore per l'audit
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account_id.to_string())
        .exec()
        .await?;
    let updated = db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("active"))
        .update(values! {
            password_hash: hash,
            email_verified_at: db::raw!("coalesce(email_verified_at, now())"),
        })
        .await?;
    if updated == 0 {
        return Err(AppError::TokenInvalid.into());
    }
    // chi cambia la password per un'intrusione la chiude tutta: sessioni, passkey e app collegate
    // (MCP) che qualcuno può aver aggiunto con una sessione rubata; si riaggiungono dopo l'accesso
    db::table("sessions")
        .filter(col("user_id").eq(account_id))
        .delete()
        .await?;
    models::AccountPasskey::query()
        .filter(models::AccountPasskey::account_id.eq(account_id))
        .delete()
        .await?;
    db::table("oauth_grant")
        .filter(col("account_id").eq(account_id) & col("revoked_at").is_null())
        .update(values! { revoked_at: db::raw!("now()") })
        .await?;
    let email = db::table("account")
        .select([db::raw!("lower(email)")])
        .filter(col("id").eq(account_id));
    db::table("login_attempt")
        .filter(col("email").eq(email))
        .delete()
        .await?;
    Ok(NoContent)
}
