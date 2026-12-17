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
    // SQL: upsert che riprende il dominio solo se non è attivo per un altro ente (`where`)
    crate::sql::query_built(&format!(
        "insert into platform.tenant_domain (host, tenant_id, verification_token) values ($1, $2, $3)
         on conflict (host) do update
            set tenant_id = excluded.tenant_id, verification_token = excluded.verification_token,
                status = 'pending', verified_at = null, last_checked_at = null, is_primary = false
            where platform.tenant_domain.status <> 'active' or platform.tenant_domain.tenant_id = excluded.tenant_id
         returning {COLUMNS}"
    ))
    .bind(host)
    .bind(tenant_id)
    .bind(token)
    .optional::<Domain>()
    .await
}
