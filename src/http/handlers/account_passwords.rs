//! La password dell'account cambiata da dentro, con quella attuale: le altre sessioni si chiudono
//! e all'email di accesso parte un avviso.

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::http::NoContent;
use serde_json::json;

use crate::actions::accounts::{check_password, notify};
use crate::auth::{Checked, CurrentAccount};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::models::Account;

/// Tentativi con la password attuale, per account, in 15 minuti.
const MAX_ATTEMPTS: i32 = 10;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AccountPasswordChange {
    pub current_password: String,
    /// Da 10 a 200 caratteri.
    pub password: String,
}

/// Cambia la password con quella attuale: questa sessione resta (con un cookie nuovo), le altre
/// si chiudono, all'email di accesso arriva un avviso. Senza password (passkey, SSO, link) si
/// sceglie dalla reimpostazione via email.
#[utoipa::path(put, path = "/me/password", tag = "auth", request_body = AccountPasswordChange,
    security(("session" = [])),
    responses((status = 204, description = "Cambiata"),
              (status = 400, body = ErrorBody, description = "`auth.wrong_password`, `auth.password_too_short`"),
              (status = 409, body = ErrorBody, description = "`auth.no_password`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn update(
    current: CurrentAccount,
    auth: Auth<Account>,
    Valid(p): Valid<AccountPasswordChange>,
) -> laravel::Result<NoContent> {
    if crate::guard::hit(&format!("account-password|{}", current.id), 900).await? > MAX_ATTEMPTS {
        return Err(AppError::TooManyAttempts.into());
    }
    let hash = crate::actions::data::account_passwords::password_hash(current.id).await?;
    if hash.is_none() {
        return Err(AppError::NoPassword.into());
    }
    if crate::auth::check_password(&p.current_password, hash.as_deref()).await == Checked::Wrong {
        return Err(AppError::WrongPassword.into());
    }
    check_password(&p.password)?;

    auth.update_password(&Password::from(p.password)).await?;
    crate::actions::data::password_resets::cancel_tokens(current.id).await?;
    notify(current.id, "account-password-changed", json!({})).await?;
    Ok(NoContent)
}
