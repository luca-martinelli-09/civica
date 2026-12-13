//! Le query di `http::handlers::api_enrollments`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiEnrollment {
    pub id: Uuid,
    /// `pending_payment`, `pending_approval`, `waitlisted`, `active`, `trial`, `suspended`,
    /// `withdrawn`, `transferred`, `rejected`…
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: Option<NaiveDate>,
    pub offer_id: Uuid,
    pub offer_code: String,
    pub offer_name: String,
}

/// Una pagina di iscrizioni per id dopo `cursor`, coi filtri facoltativi; `limit` righe al massimo.
pub async fn page(
    status: Option<&str>,
    offer_id: Option<Uuid>,
    created_since: Option<DateTime<Utc>>,
    cursor: Option<Uuid>,
    limit: i64,
    locale: &str,
) -> laravel::Result<Vec<ApiEnrollment>> {
    // SQL: filtri facoltativi, cursore, nome nella lingua e date chrono del contratto
    crate::sql::query(
        "select e.id, e.status, e.created_at, p.id as person_id, p.first_name, p.last_name, p.birth_date,
                f.id as offer_id, f.code as offer_code, coalesce(f.name_i18n ->> $6, f.name_i18n ->> 'it') as offer_name
         from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
         where ($1::text is null or e.status = $1) and ($2::uuid is null or e.offer_id = $2)
           and ($3::timestamptz is null or e.created_at >= $3) and ($4::uuid is null or e.id > $4)
           and p.deleted_at is null
         order by e.id limit $5",
    )
    .bind(status)
    .bind(offer_id)
    .bind(created_since)
    .bind(cursor)
    .bind(limit)
    .bind(locale)
    .all()
    .await
}
