//! Accessi falliti di tutta la piattaforma, per la console: per ente e per indirizzo, con gli allarmi.

use crate::http::Query;
use laravel::db;
use laravel::http::Json;
use serde::Serialize;

use crate::auth::Operator;
use crate::error::ErrorBody;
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

#[derive(Serialize, utoipa::ToSchema)]
pub struct LoginFailures {
    pub hours: i32,
    pub total: i64,
    pub by_tenant: Vec<FailureByTenant>,
    pub by_ip: Vec<FailureByIp>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FailuresQuery {
    /// Ore indietro, predefinite 24 (al massimo 720).
    pub hours: Option<i32>,
}

/// Accessi falliti di tutta la piattaforma, per ente e per indirizzo, con gli allarmi.
#[utoipa::path(get, path = "/platform/login-failures", tag = "platform", params(FailuresQuery),
    responses((status = 200, body = LoginFailures), (status = 401, body = ErrorBody)))]
pub async fn index(
    _operator: Operator,
    Query(q): Query<FailuresQuery>,
) -> laravel::Result<Json<LoginFailures>> {
    let hours = q.hours.unwrap_or(24).clamp(1, 720);
    let total = db::table("platform.login_failure")
        .filter(db::raw!(
            "at > now() - make_interval(hours => {hours}::int)"
        ))
        .count()
        .await? as i64;
    // SQL: conteggi distinti per ente e soglia d'allarme, date chrono del contratto
    let by_tenant = crate::sql::query(
        "select t.slug, t.name, count(*) as failures, count(distinct f.email_hash) as accounts,
                count(distinct f.ip) as ips, max(f.at) as last_at, count(*) >= $2 as alert
         from platform.login_failure f join platform.tenant t on t.id = f.tenant_id
         where f.at > now() - make_interval(hours => $1)
         group by t.slug, t.name order by failures desc limit 50",
    )
    .bind(hours)
    .bind(TENANT_FAILURES)
    .all()
    .await?;
    // SQL: conteggi distinti per indirizzo (`host(ip)`) e soglia d'allarme
    let by_ip = crate::sql::query(
        "select host(f.ip) as ip, count(*) as failures, count(distinct f.tenant_id) as tenants,
                count(distinct f.email_hash) as accounts, max(f.at) as last_at,
                count(distinct f.tenant_id) >= $2 as alert
         from platform.login_failure f
         where f.at > now() - make_interval(hours => $1) and f.ip is not null
         group by f.ip order by tenants desc, failures desc limit 50",
    )
    .bind(hours)
    .bind(SPRAY_TENANTS)
    .all()
    .await?;
    Ok(Json(LoginFailures {
        hours,
        total,
        by_tenant,
        by_ip,
    }))
}
