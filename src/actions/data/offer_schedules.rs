//! Le query di `http::handlers::offer_schedules`.

use chrono::{DateTime, NaiveDateTime, Utc};
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Schedule {
    pub id: Uuid,
    /// Primo inizio, in ora locale.
    pub dtstart: NaiveDateTime,
    pub duration_minutes: i32,
    /// Regola RFC 5545 senza `DTSTART` (es. `FREQ=WEEKLY;BYDAY=MO,WE`); vuota = una volta sola.
    pub rrule: Option<String>,
    pub space_id: Option<Uuid>,
    pub space_name: Option<String>,
    pub staff_person_id: Option<Uuid>,
    pub staff_name: Option<String>,
}

const SCHEDULES: &str = "select c.id, c.dtstart, c.duration_minutes, c.rrule,
            c.space_id, coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it') as space_name,
            c.staff_person_id, nullif(concat_ws(' ', p.first_name, p.last_name), '') as staff_name
     from offer_schedule c
     left join space s on s.tenant_id = c.tenant_id and s.id = c.space_id
     left join person p on p.tenant_id = c.tenant_id and p.id = c.staff_person_id";

/// I calendari dell'offerta, dal primo inizio, coi nomi nella lingua data.
pub async fn list(offer: Uuid, locale: &str) -> laravel::Result<Vec<Schedule>> {
    // SQL: la durata è un `interval` e l'inizio un `timestamp` del contratto (chrono)
    crate::sql::query_built(&format!(
        "{SCHEDULES} where c.offer_id = $1 order by c.dtstart"
    ))
    .bind(offer)
    .bind(locale)
    .all()
    .await
}

/// Aggiunge un calendario all'offerta e ne restituisce l'id.
pub async fn insert(
    offer: Uuid,
    dtstart: NaiveDateTime,
    duration_minutes: i32,
    rrule: Option<&str>,
    space_id: Option<Uuid>,
    staff_person_id: Option<Uuid>,
) -> laravel::Result<Uuid> {
    // SQL: insert con `returning id`
    crate::sql::query(
        "insert into offer_schedule (offer_id, dtstart, duration_minutes, rrule, space_id, staff_person_id)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(offer)
    .bind(dtstart)
    .bind(duration_minutes)
    .bind(rrule)
    .bind(space_id)
    .bind(staff_person_id)
    .scalar_one()
    .await
}

/// Toglie le occorrenze future non registrate del calendario; restituisce i loro id e inizi.
pub async fn delete_future(id: Uuid) -> laravel::Result<Vec<(Uuid, DateTime<Utc>)>> {
    // SQL: `delete … returning`, le lezioni tolte liberano poi il loro spazio
    crate::sql::query(
        "delete from occurrence where schedule_id = $1 and starts_at > (now() at time zone 'utc') and state is null and recorded_at is null
         returning id, starts_at at time zone 'UTC'",
    )
    .bind(id)
    .all()
    .await
}

/// Toglie il calendario; restituisce quante righe ha tolto.
pub async fn delete(id: Uuid) -> laravel::Result<u64> {
    db::table("offer_schedule")
        .filter(col("id").eq(id))
        .delete()
        .await
}

/// Modifica il calendario; restituisce la sua offerta, se c'è.
pub async fn update(
    id: Uuid,
    dtstart: NaiveDateTime,
    duration_minutes: i32,
    rrule: Option<&str>,
    space_id: Option<Uuid>,
    staff_person_id: Option<Uuid>,
) -> laravel::Result<Option<Uuid>> {
    // SQL: update con `returning offer_id`
    crate::sql::query(
        "update offer_schedule set dtstart = $2, duration_minutes = $3, rrule = $4, space_id = $5, staff_person_id = $6
         where id = $1 returning offer_id",
    )
    .bind(id)
    .bind(dtstart)
    .bind(duration_minutes)
    .bind(rrule)
    .bind(space_id)
    .bind(staff_person_id)
    .scalar_optional()
    .await
}
