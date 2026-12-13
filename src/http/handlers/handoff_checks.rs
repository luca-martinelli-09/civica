//! La verifica di un token di passaggio fra domini: di chi è, senza usarlo.

use crate::http::Valid;
use laravel::http::Json;
use serde::Serialize;

use crate::auth::token_hash;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::magic_links::TokenRequest;
use crate::tenancy::Tenant;

#[derive(Serialize, utoipa::ToSchema)]
pub struct HandoffAccount {
    /// L'account con cui si entrerà: la pagina lo mostra prima di chiedere la conferma.
    pub email: String,
}

/// Arrivo sul dominio: di chi è il token, senza usarlo. La pagina d'arrivo lo mostra e chiede la
/// conferma, così un collegamento di passaggio mandato da altri non fa entrare a sua insaputa.
#[utoipa::path(post, path = "/auth/handoff/checks", tag = "auth", request_body = TokenRequest,
    responses((status = 200, body = HandoffAccount),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn store(
    _tenant: Tenant,
    Valid(req): Valid<TokenRequest>,
) -> laravel::Result<Json<HandoffAccount>> {
    let email = crate::actions::data::handoffs::token_email(token_hash(&req.token))
        .await?
        .ok_or(AppError::TokenInvalid)?;
    Ok(Json(HandoffAccount { email }))
}
