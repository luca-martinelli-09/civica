//! Le query di `http::handlers::networks`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Un ente della rete: id, nome, slug, stato, aggregati concessi, adesione.
pub type MemberRow = (
    Uuid,
    String,
    String,
    String,
    crate::sql::Jsonb<Vec<String>>,
    Option<DateTime<Utc>>,
);

/// Gli incassi riusciti dell'anno, nell'ente della transazione.
pub async fn revenue_of_year(year: i32) -> laravel::Result<i64> {
    Ok(db::table("payment")
        .filter(col("status").eq("succeeded") & col("received_on").year().eq(year))
        .sum::<i64>("amount_cents")
        .await?
        .unwrap_or(0))
}

/// La rete di cui l'ente è capofila (id e nome), se ne ha una.
pub async fn owned_by(tenant: Uuid) -> laravel::Result<Option<(Uuid, String)>> {
    db::table("platform.network")
        .select(["id", "name"])
        .filter(col("owner_tenant_id").eq(tenant))
        .first()
        .await
}

/// Gli enti della rete, per stato e nome.
pub async fn members(network: Uuid) -> laravel::Result<Vec<MemberRow>> {
    // SQL: gli aggregati concessi sono un jsonb, con date chrono del contratto
    crate::sql::query(
        "select t.id, t.name, t.slug, m.status, m.shares, m.joined_at at time zone 'UTC'
         from platform.network_member m join platform.tenant t on t.id = m.tenant_id
         where m.network_id = $1 order by m.status, t.name",
    )
    .bind(network)
    .all()
    .await
}

/// Apre la rete dell'ente; 0 se ne ha già una.
pub async fn create(tenant: Uuid, name: &str) -> laravel::Result<u64> {
    db::table("platform.network")
        .insert_or_ignore(values! { owner_tenant_id: tenant, name: name })
        .await
}
