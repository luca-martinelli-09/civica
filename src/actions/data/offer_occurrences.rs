//! Le query di `http::handlers::offer_occurrences`.

use chrono::{DateTime, NaiveDateTime, Utc};
use uuid::Uuid;

use crate::actions::register::{staff_busy, with_type};
use crate::error::AppError;
use crate::sql::Fetch as _;

/// Calendario da espandere: id, inizio, minuti, regola, spazio, insegnante.
pub type Plan = (
    Uuid,
    NaiveDateTime,
    i32,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
);

/// I calendari dell'offerta.
pub async fn plans(offer: Uuid) -> laravel::Result<Vec<Plan>> {
    // SQL: la durata è un `interval`
    crate::sql::query(
        "select id, dtstart, duration_minutes, rrule, space_id, staff_person_id
             from offer_schedule where offer_id = $1",
    )
    .bind(offer)
    .all()
    .await
}

/// Il modo d'erogazione del tipo dell'offerta; niente se l'offerta non c'è.
pub async fn delivery(offer: Uuid) -> laravel::Result<Option<Option<String>>> {
    with_type(offer).select(["t.delivery"]).first().await
}

/// Crea una lezione fuori calendario; restituisce id, inizio e fine. Insegnante occupato:
/// `occurrence.staff_busy`.
pub async fn insert_extra(
    offer: Uuid,
    starts_at: NaiveDateTime,
    duration_minutes: i32,
    staff: Option<Uuid>,
    space: Option<Uuid>,
    enrollment: Option<Uuid>,
) -> Result<(Uuid, DateTime<Utc>, DateTime<Utc>), AppError> {
    // SQL: inizio e fine dall'ora locale con `at time zone` del database, anche la notte del cambio d'ora
    crate::sql::query(
        "insert into occurrence (offer_id, origin, starts_at, ends_at, staff_person_id, space_id, enrollment_id)
         values ($1, 'extra', ($2::timestamp at time zone 'Europe/Rome') at time zone 'UTC',
                 (($2::timestamp + make_interval(mins => $3)) at time zone 'Europe/Rome') at time zone 'UTC', $4, $5, $6)
         returning id, starts_at at time zone 'UTC', ends_at at time zone 'UTC'",
    )
    .bind(offer)
    .bind(starts_at)
    .bind(duration_minutes)
    .bind(staff)
    .bind(space)
    .bind(enrollment)
    .one()
    .await
    .map_err(staff_busy)
}
