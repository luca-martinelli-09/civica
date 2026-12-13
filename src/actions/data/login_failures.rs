//! Le query di `http::handlers::login_failures`.

use laravel::db;
use serde::Serialize;

use crate::sql::Fetch as _;

/// Soglie del monitoraggio: un indirizzo che fallisce su più enti, o un ente con tanti fallimenti.
const SPRAY_TENANTS: i64 = 3;
const TENANT_FAILURES: i64 = 50;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FailureByTenant {
    pub slug: String,
    pub name: String,
    pub failures: i64,
    /// Account diversi presi di mira.
    pub accounts: i64,
    pub ips: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_at: chrono::DateTime<chrono::Utc>,
    /// Oltre la soglia dell'ente.
    pub alert: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FailureByIp {
    pub ip: String,
    pub failures: i64,
    pub tenants: i64,
    pub accounts: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_at: chrono::DateTime<chrono::Utc>,
    /// Lo stesso indirizzo prova su più enti: probabile attacco con credenziali rubate.
    pub alert: bool,
}

/// Gli accessi falliti delle ultime `hours` ore.
pub async fn total(hours: i32) -> laravel::Result<i64> {
    Ok(db::table("platform.login_failure")
        .filter(db::raw!(
            "at > now() - make_interval(hours => {hours}::int)"
        ))
        .count()
        .await? as i64)
}

/// Gli accessi falliti delle ultime `hours` ore per ente, con l'allarme.
pub async fn by_tenant(hours: i32) -> laravel::Result<Vec<FailureByTenant>> {
    // SQL: conteggi distinti per ente e soglia d'allarme, date chrono del contratto
    crate::sql::query(
        "select t.slug, t.name, count(*) as failures, count(distinct f.email_hash) as accounts,
                count(distinct f.ip) as ips, max(f.at) as last_at, count(*) >= $2 as alert
         from platform.login_failure f join platform.tenant t on t.id = f.tenant_id
         where f.at > now() - make_interval(hours => $1)
         group by t.slug, t.name order by failures desc limit 50",
    )
    .bind(hours)
    .bind(TENANT_FAILURES)
    .all()
    .await
}

/// Gli accessi falliti delle ultime `hours` ore per indirizzo, con l'allarme.
pub async fn by_ip(hours: i32) -> laravel::Result<Vec<FailureByIp>> {
    // SQL: conteggi distinti per indirizzo e soglia d'allarme
    crate::sql::query(
        "select f.ip, count(*) as failures, count(distinct f.tenant_id) as tenants,
                count(distinct f.email_hash) as accounts, max(f.at) as last_at,
                count(distinct f.tenant_id) >= $2 as alert
         from platform.login_failure f
         where f.at > now() - make_interval(hours => $1) and f.ip is not null
         group by f.ip order by tenants desc, failures desc limit 50",
    )
    .bind(hours)
    .bind(SPRAY_TENANTS)
    .all()
    .await
}
