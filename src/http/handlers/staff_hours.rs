//! Ore dello staff in un periodo, dalle occorrenze registrate.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Query;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::register::PeriodQuery;
use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, has};
use crate::support::time::to_utc;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StaffHours {
    pub staff_person_id: Uuid,
    pub staff_name: String,
    /// Occorrenze registrate con uno stato che conta come svolta.
    pub held: i64,
    pub held_minutes: i64,
    /// Registrate come non svolte (annullate, festività…).
    pub not_held: i64,
    /// Già finite e ancora da registrare.
    pub to_record: i64,
}

/// Ore dello staff in un periodo, dalle occorrenze registrate. Chi ha `person.read` vede tutti,
/// gli altri solo le proprie.
#[utoipa::path(get, path = "/staff-hours", tag = "register", params(PeriodQuery),
    security(("session" = [])), responses((status = 200, body = Vec<StaffHours>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<PeriodQuery>,
) -> laravel::Result<Json<Vec<StaffHours>>> {
    let all = has(current.id, PERSON_READ).await?;
    // SQL: aggregati con `filter` e minuti da un intervallo
    let rows = crate::sql::query(
        "select o.staff_person_id, concat_ws(' ', p.first_name, p.last_name) as staff_name,
                count(*) filter (where o.state is not null and o.active) as held,
                coalesce(sum(extract(epoch from o.ends_at - o.starts_at) / 60)
                         filter (where o.state is not null and o.active), 0)::bigint as held_minutes,
                count(*) filter (where o.state is not null and not o.active) as not_held,
                count(*) filter (where o.state is null and o.ends_at < now()) as to_record
         from occurrence o join person p on p.tenant_id = o.tenant_id and p.id = o.staff_person_id
         where o.starts_at >= $1 and o.starts_at < $2 and ($3 or o.staff_person_id = $4)
         group by o.staff_person_id, p.first_name, p.last_name
         order by p.last_name, p.first_name",
    )
    .bind(to_utc(q.from))
    .bind(to_utc(q.to))
    .bind(all)
    .bind(current.person_id).all()
    .await?;
    Ok(Json(rows))
}
