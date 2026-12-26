//! La conferma della reimpostazione della password con il token ricevuto per email.

use laravel::http::NoContent;

use crate::actions::accounts::{Purpose, check_password, consume, hash_password_blocking};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::models;
use crate::tenancy::Tenant;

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
#[utoipa::path(post, path = "/auth/password-reset/confirmation", tag = "auth", request_body = NewPasswordRequest,
    responses((status = 204, description = "Password cambiata: accedere di nuovo"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`, `auth.password_too_short`")))]
pub async fn store(
    _tenant: Tenant,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(req): Valid<NewPasswordRequest>,
) -> laravel::Result<NoContent> {
    check_password(&req.password)?;
    // prima il token: l'hash costa, e senza un token buono non si calcola
    let account_id = consume(&req.token, Purpose::PasswordReset).await?;
    let hash = hash_password_blocking(req.password).await?;
    crate::actions::data::password_resets::set_audit_author(account_id).await?;
    let updated = crate::actions::data::password_resets::set_password(account_id, hash).await?;
    if !updated {
        return Err(AppError::TokenInvalid.into());
    }
    // chi cambia la password per un'intrusione la chiude tutta: sessioni, passkey e app collegate
    // (MCP) che qualcuno può aver aggiunto con una sessione rubata; si riaggiungono dopo l'accesso
    crate::actions::data::password_resets::delete_sessions(account_id).await?;
    models::AccountPasskey::query()
        .filter(models::AccountPasskey::account_id.eq(account_id))
        .delete()
        .await?;
    crate::actions::data::password_resets::revoke_grants(account_id).await?;
    crate::actions::data::password_resets::cancel_tokens(account_id).await?;
    crate::actions::data::password_resets::unlink_identities(account_id).await?;
    crate::actions::data::password_resets::clear_login_attempts(account_id).await?;
    Ok(NoContent)
}
