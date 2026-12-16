//! Le query di `http::handlers::space_closures`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Aggiunge la chiusura dello spazio; restituisce il suo id.
pub async fn insert(
    space: Uuid,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    reason: &str,
    account_id: Uuid,
) -> laravel::Result<Uuid> {
    // SQL: gli istanti sono `timestamp` in UTC, da un parametro con fuso
    crate::sql::query(
        "insert into space_closure (space_id, starts_at, ends_at, reason, created_by_account_id)
         values ($1, $2::timestamptz at time zone 'UTC', $3::timestamptz at time zone 'UTC', $4, $5) returning id",
    )
    .bind(space)
    .bind(starts_at)
    .bind(ends_at)
    .bind(reason)
    .bind(account_id)
    .scalar_one()
    .await
}

/// Toglie una chiusura; dice quante righe ha tolto.
pub async fn delete(id: Uuid) -> laravel::Result<u64> {
    db::table("space_closure")
        .filter(col("id").eq(id))
        .delete()
        .await
}

/// Modifica una chiusura; restituisce il suo spazio, se c'è.
pub async fn update(
    id: Uuid,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    reason: &str,
) -> laravel::Result<Option<Uuid>> {
    // SQL: come in `insert`, con `returning space_id`
    crate::sql::query(
        "update space_closure set starts_at = $2::timestamptz at time zone 'UTC',
                ends_at = $3::timestamptz at time zone 'UTC', reason = $4
         where id = $1 returning space_id",
    )
    .bind(id)
    .bind(starts_at)
    .bind(ends_at)
    .bind(reason)
    .scalar_optional()
    .await
}
