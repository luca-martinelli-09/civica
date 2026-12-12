//! I client MCP autorizzati dall'account, e la revoca.

use chrono::{DateTime, Utc};
use laravel::db::{self, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::OauthGrant;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ConnectedApp {
    pub id: Uuid,
    pub client_name: String,
    /// `read` se nessuna area è in scrittura, altrimenti `write`.
    pub scope: String,
    /// Il livello concesso in ogni area del consenso.
    #[sqlx(json)]
    pub levels: std::collections::BTreeMap<String, crate::actions::oauth::Level>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_used_at: Option<DateTime<Utc>>,
}

/// I client MCP autorizzati dall'account e non revocati.
#[utoipa::path(get, path = "/oauth/grants", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Vec<ConnectedApp>), (status = 401, body = ErrorBody)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ConnectedApp>>> {
    // SQL: il nome del client da un'altra tabella, date chrono del contratto
    let rows = crate::sql::query_built(&format!(
        "select g.id, c.client_name, g.scope, {} as levels, g.created_at, g.last_used_at
         from oauth_grant g join oauth_client c on c.tenant_id = g.tenant_id and c.id = g.client_id
         where g.account_id = $1 and g.revoked_at is null
         order by g.created_at desc",
        crate::actions::oauth::GRANT_LEVELS
    ))
    .bind(current.id)
    .bind(crate::actions::oauth::area_names())
    .all()
    .await?;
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
