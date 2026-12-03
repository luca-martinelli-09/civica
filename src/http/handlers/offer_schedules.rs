//! Calendari di un'offerta (ricorrenza RFC 5545 in ora locale, con spazio e insegnante): elencare,
//! aggiungere, togliere. La logica del registro è in `actions::register`.

use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::{NaiveDateTime, Utc};
use laravel::db::{self, col};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::register::starts;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::OfferPolicy;
use crate::support::time::to_naive_datetime;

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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ScheduleInput {
    #[schema(value_type = NaiveDateTime)]
    pub dtstart: laravel::time::civil::DateTime,
    pub duration_minutes: i32,
    pub rrule: Option<String>,
    pub space_id: Option<Uuid>,
    pub staff_person_id: Option<Uuid>,
}

const SCHEDULES: &str = "select c.id, c.dtstart, (extract(epoch from c.duration) / 60)::int as duration_minutes, c.rrule,
            c.space_id, coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it') as space_name,
            c.staff_person_id, nullif(concat_ws(' ', p.first_name, p.last_name), '') as staff_name
     from offer_schedule c
     left join space s on s.tenant_id = c.tenant_id and s.id = c.space_id
     left join person p on p.tenant_id = c.tenant_id and p.id = c.staff_person_id";

/// Calendari di un'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/schedules", tag = "register", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Schedule>)))]
pub async fn index(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
) -> laravel::Result<Json<Vec<Schedule>>> {
    current.authorize(OfferPolicy::view_any, ()).await?;
    // SQL: la durata è un `interval` e l'inizio un `timestamp` del contratto (chrono)
    let rows = crate::sql::query_built(&format!(
        "{SCHEDULES} where c.offer_id = $1 order by c.dtstart"
    ))
    .bind(offer)
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(rows))
}

/// Aggiunge un calendario all'offerta. Permesso `offer.manage`.
#[utoipa::path(post, path = "/offers/{offer}/schedules", tag = "register", params(("offer" = Uuid, Path)),
    request_body = ScheduleInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)")))]
pub async fn store(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(c): Valid<ScheduleInput>,
) -> laravel::Result<Created<Saved>> {
    if c.duration_minutes <= 0 {
        return Err(AppError::OccurrenceInvalid("durata".into()).into());
    }
    let dtstart = to_naive_datetime(c.dtstart);
    // la regola si prova subito, così un errore non arriva alla generazione
    starts(dtstart, c.rrule.as_deref(), Utc::now(), Utc::now())?;
    crate::actions::register::require_course(&current, offer, c.staff_person_id).await?;
    // SQL: la durata è un `interval`, che i modelli e il query builder non scrivono
    let id: Uuid = crate::sql::query(
        "insert into offer_schedule (offer_id, dtstart, duration, rrule, space_id, staff_person_id)
         values ($1, $2, make_interval(mins => $3), $4, $5, $6) returning id",
    )
    .bind(offer)
    .bind(dtstart)
    .bind(c.duration_minutes)
    .bind(c.rrule.as_deref().map(str::trim).filter(|r| !r.is_empty()))
    .bind(c.space_id)
    .bind(c.staff_person_id)
    .scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    Ok(Created(Saved { id }))
}

/// Toglie un calendario con le sue occorrenze future non registrate; quelle passate restano.
/// Permesso `offer.manage`.
#[utoipa::path(delete, path = "/offer-schedules/{offer_schedule}", tag = "register", params(("offer_schedule" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::manage, ()).await?;
    // SQL: `delete … returning`, le lezioni tolte liberano poi il loro spazio
    let future: Vec<Uuid> = crate::sql::query(
        "delete from occurrence where schedule_id = $1 and starts_at > now() and state is null returning id",
    )
    .bind(id).scalar_all()
    .await?;
    for o in future {
        crate::actions::spaces::release("occurrence", o).await?;
    }
    let done = db::table("offer_schedule")
        .filter(col("id").eq(id))
        .delete()
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
