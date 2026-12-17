//! Gli assistenti (client MCP) collegati da tutti gli account dell'ente, per chi gestisce le
//! integrazioni. Le proprie app ognuno le vede e le revoca in `oauth_grants`.

use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::API_KEY_MANAGE;

pub use crate::actions::data::oauth_grants::ConnectedApp;

/// Gli assistenti collegati nell'ente e non revocati, di ogni account. Permesso `api_key.manage`.
#[utoipa::path(get, path = "/oauth/connections", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Vec<ConnectedApp>), (status = 403, body = ErrorBody)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ConnectedApp>>> {
    current.require(API_KEY_MANAGE).await?;
    Ok(Json(crate::actions::data::oauth_grants::list(None).await?))
}

/// Revoca un assistente collegato da un account qualunque: i suoi token smettono subito di valere.
/// Permesso `api_key.manage`.
#[utoipa::path(delete, path = "/oauth/connections/{grant}", tag = "auth", params(("grant" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(API_KEY_MANAGE).await?;
    if crate::actions::oauth::revoke_grant(id).await? == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
