//! La conferma della nuova email di accesso, con il link ricevuto lì.

use laravel::http::NoContent;

use crate::actions::data::account_email_changes as data;
use crate::auth::token_hash;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::magic_links::TokenRequest;
use crate::tenancy::Tenant;

/// Conferma la nuova email di accesso con il link ricevuto lì: da adesso si accede con lei.
#[utoipa::path(post, path = "/auth/email-change/confirmation", tag = "auth", request_body = TokenRequest,
    responses((status = 204, description = "Email di accesso cambiata"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`"),
              (status = 409, body = ErrorBody, description = "`auth.email_taken`")))]
pub async fn store(_tenant: Tenant, Valid(req): Valid<TokenRequest>) -> laravel::Result<NoContent> {
    let (account_id, email) = data::consume_token(token_hash(&req.token))
        .await?
        .ok_or(AppError::TokenInvalid)?;
    if data::taken(&email, account_id).await? {
        return Err(AppError::EmailTaken.into());
    }
    data::act_as(account_id).await?;
    let updated = data::set_email(account_id, &email).await?;
    if updated == 0 {
        return Err(AppError::TokenInvalid.into());
    }
    // chi entrava con Google o Microsoft all'email di prima si ricollega con quella nuova
    crate::actions::data::password_resets::unlink_identities(account_id).await?;
    // i link mandati alla casella di prima e gli accessi aperti non valgono più
    crate::actions::data::password_resets::cancel_tokens(account_id).await?;
    crate::actions::data::password_resets::delete_sessions(account_id).await?;
    Ok(NoContent)
}
