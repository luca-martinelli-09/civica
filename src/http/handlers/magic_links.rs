//! Link di accesso via email: valido 15 minuti, una sola volta.

use axum::http::HeaderMap;
use laravel::http::NoContent;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::accounts::{Purpose, request_email};
use crate::http::Valid;
use crate::http::handlers::password_resets::EmailRequest;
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
