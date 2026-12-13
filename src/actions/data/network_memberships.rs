//! Le query di `http::handlers::network_memberships`.

use laravel::db::{self, col, values};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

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

/// Le reti a cui l'ente è invitato o aderisce, per nome.
pub async fn list(tenant: Uuid) -> laravel::Result<Vec<NetworkMembership>> {
    // SQL: join con la piattaforma, che non ha modelli
    crate::sql::query(
        "select n.id as network_id, n.name as network_name, t.name as owner_name, m.status, m.shares
         from platform.network_member m join platform.network n on n.id = m.network_id
         join platform.tenant t on t.id = n.owner_tenant_id
         where m.tenant_id = $1 order by n.name",
    )
    .bind(tenant)
    .all()
    .await
}

/// Aderisce alla rete (o cambia gli aggregati concessi); quante righe ha toccato.
pub async fn join(id: Uuid, tenant: Uuid, shares: &[String]) -> laravel::Result<u64> {
    // SQL: aggiorna la piattaforma, che non ha modelli
    crate::sql::query(
        "update platform.network_member set status = 'active', shares = $3, joined_at = coalesce(joined_at, now()),
                changed_at = now()
         where network_id = $1 and tenant_id = $2 and status in ('invited', 'active')",
    )
    .bind(id)
    .bind(tenant)
    .bind(serde_json::json!(shares))
    .exec()
    .await
}

/// Esce dalla rete (o rifiuta l'invito); quante righe ha toccato.
pub async fn leave(id: Uuid, tenant: Uuid) -> laravel::Result<u64> {
    db::table("platform.network_member")
        .filter(col("network_id").eq(id) & col("tenant_id").eq(tenant) & col("status").ne("left"))
        .update(values! {
            status: "left",
            shares: db::raw!("'[]'"),
            changed_at: db::raw!("now()"),
        })
        .await
}
