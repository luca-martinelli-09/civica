//! Le query di `http::handlers::domains`.

use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Domain {
    pub host: String,
    /// `pending`, `active`, `failed`, `disabled`.
    pub status: String,
    /// Valore da pubblicare nel record TXT `_verification.<host>`.
    pub verification_token: String,
    pub is_primary: bool,
    pub allow_backoffice: bool,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub verified_at: Option<chrono::DateTime<chrono::Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_checked_at: Option<chrono::DateTime<chrono::Utc>>,
}

const COLUMNS: &str =
    "host, status, verification_token, is_primary, allow_backoffice, verified_at, last_checked_at";

/// Prende il dominio per l'ente con un nuovo codice di verifica; `None` se è attivo per un altro
/// ente.
pub async fn claim(host: &str, tenant_id: Uuid, token: String) -> laravel::Result<Option<Domain>> {
    // SQL: upsert sul proprio; più enti possono chiedere lo stesso dominio, lo prende chi prova il
    // record TXT
    crate::sql::query_built(&format!(
        "insert into platform.tenant_domain (host, tenant_id, verification_token)
         select $1, $2, $3 where not exists (
             select 1 from platform.tenant_domain o
             where o.host = $1 and o.status = 'active' and o.tenant_id <> $2)
         on conflict (host, tenant_id) do update
            set verification_token = excluded.verification_token,
                status = 'pending', verified_at = null, last_checked_at = null, is_primary = false
         returning {COLUMNS}"
    ))
    .bind(host)
    .bind(tenant_id)
    .bind(token)
    .optional::<Domain>()
    .await
}

/// L'host è attivo per un altro ente.
pub async fn active_elsewhere(host: &str) -> laravel::Result<bool> {
    // SQL: l'ente della transazione
    crate::sql::query(
        "select exists (select 1 from platform.tenant_domain
                        where host = $1 and status = 'active' and tenant_id <> app_tenant())",
    )
    .bind(host)
    .scalar_one()
    .await
}
