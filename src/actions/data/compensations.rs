//! Le query di `http::handlers::compensations`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Compensation {
    pub id: Uuid,
    pub engagement_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub amount_cents: i64,
    pub payout_batch_id: Option<Uuid>,
}

/// I compensi, solo i non pagati o di una persona se chiesto, dal periodo più recente.
pub async fn list(unpaid: bool, person: Option<Uuid>) -> laravel::Result<Vec<Compensation>> {
    // SQL: nomi da incarico e persona, e il contratto in chrono
    crate::sql::query(
        "select c.id, c.engagement_id, g.person_id, p.first_name || ' ' || p.last_name as person_name,
                c.period_start, c.period_end, c.amount_cents, c.payout_batch_id
         from compensation c join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
         join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         where (not $1 or c.payout_batch_id is null) and ($2::uuid is null or g.person_id = $2)
         order by c.period_end desc, p.last_name",
    )
    .bind(unpaid)
    .bind(person).all()
    .await
}
