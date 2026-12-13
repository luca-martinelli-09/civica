//! Le query di `http::handlers::passkeys`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PasskeyInfo {
    pub id: Uuid,
    pub name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: chrono::DateTime<chrono::Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Gli identificativi delle credenziali già registrate dall'account.
pub async fn credential_ids(account: Uuid) -> laravel::Result<Vec<Vec<u8>>> {
    db::table("account_passkey")
        .filter(col("account_id").eq(account))
        .pluck("credential_id")
        .await
}

/// Salva la passkey sull'account; `None` se la credenziale c'era già.
pub async fn insert(
    account: Uuid,
    credential_id: Vec<u8>,
    credential: serde_json::Value,
    name: String,
) -> laravel::Result<Option<PasskeyInfo>> {
    // SQL: `on conflict do nothing returning`: una credenziale già registrata non si aggiunge due volte
    crate::sql::query(
        "insert into account_passkey (account_id, credential_id, credential, name) values ($1, $2, $3, $4)
         on conflict (tenant_id, credential_id) do nothing
         returning id, name, created_at, last_used_at",
    )
    .bind(account)
    .bind(credential_id)
    .bind(credential)
    .bind(name)
    .optional()
    .await
}
