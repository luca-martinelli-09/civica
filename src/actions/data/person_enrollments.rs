//! Le query di `http::handlers::person_enrollments`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonEnrollment {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub status: String,
    pub participant_category: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
}

/// Le iscrizioni della persona, prima quelle in corso, poi le più recenti.
pub async fn list(person: Uuid, locale: &str) -> laravel::Result<Vec<PersonEnrollment>> {
    // SQL: nome dell'offerta tradotto dal jsonb, join sull'offerta
    crate::sql::query(
        "select e.id, e.offer_id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name,
                e.status, e.participant_category, e.created_at
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.person_id = $1
         order by e.status in ('withdrawn', 'rejected', 'transferred', 'completed'), e.created_at desc",
    )
    .bind(person)
    .bind(locale)
    .all()
    .await
}
