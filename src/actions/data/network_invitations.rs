//! Le query di `http::handlers::network_invitations`.

use laravel::db::{self, col};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// La rete di cui l'ente è capofila.
pub async fn network_of(owner: Uuid) -> laravel::Result<Option<Uuid>> {
    db::table("platform.network")
        .filter(col("owner_tenant_id").eq(owner))
        .value("id")
        .await
}

/// L'ente attivo con questo indirizzo (ripulito e in minuscolo).
pub async fn active_tenant(slug: &str) -> laravel::Result<Option<Uuid>> {
    db::table("platform.tenant")
        .filter(db::raw!("slug = lower(trim({slug}))") & col("status").eq("active"))
        .value("id")
        .await
}

/// Invita l'ente nella rete; un ente uscito torna invitato.
pub async fn invite(network: Uuid, tenant: Uuid) -> laravel::Result<u64> {
    // SQL: upsert con la `where`: si reinvita solo un ente uscito
    crate::sql::query(
        "insert into platform.network_member (network_id, tenant_id) values ($1, $2)
         on conflict (network_id, tenant_id) do update set status = 'invited', changed_at = now()
         where platform.network_member.status = 'left'",
    )
    .bind(network)
    .bind(tenant)
    .exec()
    .await
}
