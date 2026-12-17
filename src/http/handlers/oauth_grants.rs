//! I client MCP autorizzati dall'account, e la revoca.

use laravel::db::{self, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::OauthGrant;

pub use crate::actions::data::oauth_grants::ConnectedApp;

/// I client MCP autorizzati dall'account e non revocati.
#[utoipa::path(get, path = "/oauth/grants", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Vec<ConnectedApp>), (status = 401, body = ErrorBody)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ConnectedApp>>> {
    let rows = crate::actions::data::oauth_grants::list(Some(current.id)).await?;
    Ok(Json(rows))
}

/// Revoca un client autorizzato: i suoi token smettono subito di valere.
#[utoipa::path(delete, path = "/oauth/grants/{grant}", tag = "auth", params(("grant" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let done = OauthGrant::query()
        .filter(
            OauthGrant::id.eq(id)
                & OauthGrant::account_id.eq(current.id)
                & OauthGrant::revoked_at.is_null(),
        )
        .update_values(values! { revoked_at: db::raw!("now()") })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
