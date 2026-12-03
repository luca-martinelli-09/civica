//! I compensi registrati.

use crate::http::Query;
use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::models::StaffPolicy;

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

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CompensationQuery {
    /// Solo quelli non ancora in una distinta.
    #[serde(default)]
    pub unpaid: bool,
    #[param(nullable)]
    pub person_id: Option<Uuid>,
}

/// I compensi registrati. Permesso `person.read`.
#[utoipa::path(get, path = "/compensations", tag = "staff", params(CompensationQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Compensation>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<CompensationQuery>,
) -> laravel::Result<Json<Vec<Compensation>>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    // SQL: nomi da incarico e persona, e il contratto in chrono
    let rows = crate::sql::query(
        "select c.id, c.engagement_id, g.person_id, p.first_name || ' ' || p.last_name as person_name,
                c.period_start, c.period_end, c.amount_cents, c.payout_batch_id
         from compensation c join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
         join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         where (not $1 or c.payout_batch_id is null) and ($2::uuid is null or g.person_id = $2)
         order by c.period_end desc, p.last_name",
    )
    .bind(q.unpaid)
    .bind(q.person_id).all()
    .await?;
    Ok(Json(rows))
}
