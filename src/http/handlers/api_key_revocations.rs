//! La revoca di una chiave dell'API: da subito non apre più nulla.

use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::API_KEY_MANAGE;

/// Revoca una chiave: da subito non apre più nulla. Permesso `api_key.manage`.
#[utoipa::path(post, path = "/api-keys/{api_key}/revocation", tag = "public-api", params(("api_key" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(API_KEY_MANAGE).await?;
    let done = crate::actions::data::api_keys::revoke(id).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
