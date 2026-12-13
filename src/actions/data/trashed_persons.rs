//! Le query di `http::handlers::trashed_persons`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::trash::RETENTION_DAYS;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TrashedPerson {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub deleted_at: DateTime<Utc>,
    pub deleted_by: Option<String>,
    /// Ultimo giorno utile per il ripristino.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub restorable_until: DateTime<Utc>,
}

/// Le persone nel cestino ancora ripristinabili, dalla più recente.
pub async fn list() -> laravel::Result<Vec<TrashedPerson>> {
    // SQL: termine in giorni di calendario nel fuso dell'ente (`make_interval`) e nome di chi ha
    // eliminato, da account e persona
    crate::sql::query(
        "select p.id, p.first_name, p.last_name, p.deleted_at,
                (select d.first_name || ' ' || d.last_name from account a
                 join person d on d.tenant_id = a.tenant_id and d.id = a.person_id
                 where a.id = p.deleted_by_account_id) as deleted_by,
                p.deleted_at + make_interval(days => $1) as restorable_until
         from person p
         where p.deleted_at > now() - make_interval(days => $1)
         order by p.deleted_at desc",
    )
    .bind(RETENTION_DAYS)
    .all()
    .await
}
