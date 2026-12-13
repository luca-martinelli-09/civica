//! Le query di `http::handlers::api_keys`.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::oauth::Level;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiKey {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// L'inizio della chiave, per riconoscerla.
    pub prefix: String,
    /// Il livello in ogni area (`actions::oauth::AREAS`).
    #[sqlx(json)]
    pub levels: BTreeMap<String, Level>,
    /// I permessi di `/v1` delle chiavi di prima dei livelli: valgono Lettura in `activities`.
    #[sqlx(json)]
    #[serde(skip)]
    pub scopes: Vec<String>,
    /// Chi l'ha creata: la chiave agisce come il suo account.
    pub created_by: Option<String>,
    /// Indirizzi IP o reti CIDR da cui la chiave vale; vuoto = da ovunque.
    #[sqlx(json)]
    pub allowed_ips: Vec<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub expires_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_used_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub revoked_at: Option<DateTime<Utc>>,
}

/// Tutte le chiavi, prima le attive e poi dalla più recente, con chi le ha create.
pub async fn list() -> laravel::Result<Vec<ApiKey>> {
    // SQL: il query builder non legge il jsonb in un `Vec`
    crate::sql::query(
        "select k.id, k.name, k.description, k.prefix, k.levels, k.scopes, k.allowed_ips, k.expires_at,
                k.created_at, k.last_used_at, k.revoked_at,
                coalesce(pe.first_name || ' ' || pe.last_name, a.email) as created_by
         from api_key k
         left join account a on a.tenant_id = k.tenant_id and a.id = k.created_by_account_id
         left join person pe on pe.tenant_id = a.tenant_id and pe.id = a.person_id
         order by k.revoked_at is not null, k.created_at desc",
    )
    .all()
    .await
}

/// Inserisce una chiave e ne dà l'id.
#[allow(clippy::too_many_arguments)]
pub async fn insert(
    name: &str,
    description: Option<&str>,
    prefix: &str,
    token_hash: Vec<u8>,
    levels: serde_json::Value,
    expires_at: Option<chrono::NaiveDateTime>,
    allowed_ips: serde_json::Value,
    created_by: Uuid,
) -> laravel::Result<Uuid> {
    // SQL: i livelli sono un jsonb, che il query builder non lega
    crate::sql::query(
        "insert into api_key (name, description, prefix, token_hash, scopes, levels, expires_at,
                              allowed_ips, created_by_account_id)
         values ($1, nullif(trim($2), ''), $3, $4, '[]', $5, $6, $7, $8)
         returning id",
    )
    .bind(name)
    .bind(description)
    .bind(prefix)
    .bind(token_hash)
    .bind(levels)
    .bind(expires_at)
    .bind(allowed_ips)
    .bind(created_by)
    .scalar_one()
    .await
}

/// Revoca una chiave non ancora revocata; dà le righe toccate.
pub async fn revoke(id: Uuid) -> laravel::Result<u64> {
    db::table("api_key")
        .filter(col("id").eq(id) & col("revoked_at").is_null())
        .update(values! { revoked_at: db::raw!("now()") })
        .await
}
