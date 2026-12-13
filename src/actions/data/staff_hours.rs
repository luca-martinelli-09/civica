//! Le query di `http::handlers::staff_hours`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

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

/// Le ore dello staff fra `from` e `to`: di tutti se `all`, altrimenti solo di `person_id`.
pub async fn list(
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    all: bool,
    person_id: Uuid,
) -> laravel::Result<Vec<StaffHours>> {
    // SQL: aggregati con `filter` e minuti da un intervallo
    crate::sql::query(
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
    .bind(from)
    .bind(to)
    .bind(all)
    .bind(person_id)
    .all()
    .await
}
