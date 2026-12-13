//! Le query di `http::handlers::oauth_grants`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ConnectedApp {
    pub id: Uuid,
    pub client_name: String,
    /// `read` se nessuna area è in scrittura, altrimenti `write`.
    pub scope: String,
    /// Il livello concesso in ogni area del consenso.
    #[sqlx(json)]
    pub levels: std::collections::BTreeMap<String, crate::actions::oauth::Level>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_used_at: Option<DateTime<Utc>>,
}

/// I client autorizzati dall'account e non revocati, dai più recenti.
pub async fn list(account: Uuid) -> laravel::Result<Vec<ConnectedApp>> {
    // SQL: il nome del client da un'altra tabella, date chrono del contratto
    crate::sql::query_built(&format!(
        "select g.id, c.client_name, g.scope, {} as levels, g.created_at, g.last_used_at
         from oauth_grant g join oauth_client c on c.tenant_id = g.tenant_id and c.id = g.client_id
         where g.account_id = $1 and g.revoked_at is null
         order by g.created_at desc",
        crate::actions::oauth::GRANT_LEVELS
    ))
    .bind(account)
    .bind(crate::actions::oauth::area_names())
    .all()
    .await
}
