//! La password dell'operatore della console: si cambia con quella attuale, poi le altre sessioni si chiudono.

use crate::http::Valid;
use laravel::http::NoContent;
use serde_json::json;

use crate::actions::console::record;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_operators::MIN_PASSWORD;
use crate::http::handlers::platform_profile::count_attempt;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PasswordChange {
    pub current_password: String,
    /// Almeno 12 caratteri.
    pub password: String,
}

/// Cambia la password con quella attuale; le altre sessioni si chiudono.
#[utoipa::path(post, path = "/platform/profile/password", tag = "platform", request_body = PasswordChange,
    responses((status = 204),
              (status = 400, body = ErrorBody, description = "`console.wrong_password`, `auth.password_too_short`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn store(
    operator: Operator,
    Valid(p): Valid<PasswordChange>,
) -> laravel::Result<NoContent> {
    count_attempt(&operator).await?;
    let hash = crate::actions::data::platform_profile::password_hash(operator.id).await?;
    if crate::auth::check_password(&p.current_password, hash.as_deref()).await
        == crate::auth::Checked::Wrong
        || hash.is_none()
    {
        return Err(AppError::ConsoleWrongPassword.into());
    }
    if p.password.len() > crate::actions::accounts::MAX_PASSWORD_BYTES {
        return Err(AppError::PasswordTooLong.into());
    }
    if !(MIN_PASSWORD..=200).contains(&p.password.chars().count()) {
        return Err(AppError::PasswordTooShort.into());
    }
    let new = crate::auth::hash_password(&p.password).await?;
    crate::sql::savepoint(async || -> Result<(), AppError> {
        crate::actions::data::platform_profile::set_password(operator.id, &new).await?;
        let closed = crate::actions::data::platform_profile::close_other_sessions(
            operator.id,
            operator.session_id,
        )
        .await?;
        record(
            &operator,
            "profile.password",
            Some(("operator", operator.id)),
            json!({ "sessions_closed": closed }),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}
