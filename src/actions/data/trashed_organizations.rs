//! Le query di `http::handlers::trashed_organizations`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::trash::RETENTION_DAYS;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TrashedOrganization {
    pub id: Uuid,
    pub name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub deleted_at: DateTime<Utc>,
    pub deleted_by: Option<String>,
    /// Ultimo giorno utile per il ripristino.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub restorable_until: DateTime<Utc>,
}

/// Le organizzazioni nel cestino ancora ripristinabili (non quelle unite in un'altra), dalle più recenti.
pub async fn list() -> laravel::Result<Vec<TrashedOrganization>> {
    // SQL: termine in giorni di calendario (`make_interval`) e nome di chi ha eliminato, da account
    // e persona
    crate::sql::query(
        "select o.id, o.name, o.deleted_at,
                (select d.first_name || ' ' || d.last_name from account a
                 join person d on d.tenant_id = a.tenant_id and d.id = a.person_id
                 where a.id = o.deleted_by_account_id) as deleted_by,
                o.deleted_at + make_interval(days => $1) as restorable_until
         from organization o
         where o.deleted_at > now() - make_interval(days => $1) and o.merged_into_organization_id is null
         order by o.deleted_at desc",
    )
    .bind(RETENTION_DAYS)
    .all()
    .await
}
