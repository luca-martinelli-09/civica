//! Calendari di un'offerta (ricorrenza RFC 5545 in ora locale, con spazio e insegnante): elencare,
//! aggiungere, togliere. La logica del registro è in `actions::register`.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::register::starts;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::OfferPolicy;
use crate::support::time::to_naive_datetime;

pub use crate::actions::data::offer_schedules::Schedule;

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

/// Calendari di un'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/schedules", tag = "register", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Schedule>)))]
pub async fn index(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<Schedule>>> {
    let offer = offer.id;
    current.authorize(OfferPolicy::view_any, ()).await?;
    let rows =
        crate::actions::data::offer_schedules::list(offer, &current.tenant.default_locale).await?;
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
    starts(
        dtstart,
        c.rrule.as_deref(),
        crate::support::time::now_utc(),
        crate::support::time::now_utc(),
    )?;
    crate::actions::register::require_course(&current, offer, c.staff_person_id).await?;
    let id: Uuid = crate::actions::data::offer_schedules::insert(
        offer,
        dtstart,
        c.duration_minutes,
        c.rrule.as_deref().map(str::trim).filter(|r| !r.is_empty()),
        c.space_id,
        c.staff_person_id,
    )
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
    let future = crate::actions::data::offer_schedules::delete_future(id).await?;
    for o in future {
        crate::actions::spaces::release("occurrence", o).await?;
    }
    let done = crate::actions::data::offer_schedules::delete(id).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
