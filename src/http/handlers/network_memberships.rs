//! Le reti a cui l'ente è invitato o aderisce: adesione con gli aggregati concessi, cambio e
//! uscita. Permesso `network.manage`.

use crate::http::Valid;
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::networks::invalid;
use crate::permissions::NETWORK_MANAGE;
use crate::sql::Fetch as _;

/// Aggregati che un ente può concedere.
const SHARES: [&str; 3] = ["members", "enrollments", "revenue"];

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct NetworkMembership {
    pub network_id: Uuid,
    pub network_name: String,
    /// L'ente capofila.
    pub owner_name: String,
    pub status: String,
    #[sqlx(json)]
    pub shares: Vec<String>,
}

/// Le reti a cui l'ente è invitato o aderisce, con gli aggregati che concede.
#[utoipa::path(get, path = "/network-memberships", tag = "network", security(("session" = [])),
    responses((status = 200, body = Vec<NetworkMembership>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<NetworkMembership>>> {
    current.require(NETWORK_MANAGE).await?;
    // SQL: join con la piattaforma, che non ha modelli
    let rows = crate::sql::query(
        "select n.id as network_id, n.name as network_name, t.name as owner_name, m.status, m.shares
         from platform.network_member m join platform.network n on n.id = m.network_id
         join platform.tenant t on t.id = n.owner_tenant_id
         where m.tenant_id = $1 order by n.name",
    )
    .bind(current.tenant.id).all()
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NetworkConsent {
    /// Aggregati concessi: `members`, `enrollments`, `revenue`.
    pub shares: Vec<String>,
}

/// Aderisce alla rete (o cambia gli aggregati concessi). Senza aggregati l'ente resta nella rete
/// ma la capofila non vede nulla.
#[utoipa::path(put, path = "/network-memberships/{network_membership}", tag = "network", params(("network_membership" = Uuid, Path)),
    request_body = NetworkConsent, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<NetworkConsent>,
) -> laravel::Result<NoContent> {
    if c.shares.iter().any(|s| !SHARES.contains(&s.as_str())) {
        return Err(invalid("aggregato sconosciuto").into());
    }
    let mut shares = c.shares;
    shares.sort();
    shares.dedup();
    current.require(NETWORK_MANAGE).await?;
    // SQL: aggiorna la piattaforma, che non ha modelli
    let done = crate::sql::query(
        "update platform.network_member set status = 'active', shares = $3, joined_at = coalesce(joined_at, now()),
                changed_at = now()
         where network_id = $1 and tenant_id = $2 and status in ('invited', 'active')",
    )
    .bind(id)
    .bind(current.tenant.id)
    .bind(serde_json::json!(shares)).exec()
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Esce dalla rete (o rifiuta l'invito): la capofila non vede più nulla.
#[utoipa::path(delete, path = "/network-memberships/{network_membership}", tag = "network", params(("network_membership" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(NETWORK_MANAGE).await?;
    let done = db::table("platform.network_member")
        .filter(
            col("network_id").eq(id)
                & col("tenant_id").eq(current.tenant.id)
                & col("status").ne("left"),
        )
        .update(values! {
            status: "left",
            shares: db::raw!("'[]'"),
            changed_at: db::raw!("now()"),
        })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
