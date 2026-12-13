//! Gli spazi che si possono prenotare, per chi accede, e i loro orari per il calendario.

use crate::http::Query;
use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::bookings::{BookableSpace, bookable_spaces, rules_of};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::BookingPolicy;
use crate::permissions::{PAYMENT_RECORD, has};
use crate::space_periods::Schedule;
use crate::support::time::to_naive;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OnlySpace {
    /// Solo lo spazio con questo codice: col link diretto si vede anche se è nascosto.
    #[param(nullable)]
    pub space: Option<String>,
}

/// Gli spazi che si possono prenotare; la segreteria vede anche i nascosti. Basta l'accesso.
#[utoipa::path(get, path = "/bookable-spaces", tag = "bookings", params(OnlySpace), security(("session" = [])),
    responses((status = 200, body = Vec<BookableSpace>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<OnlySpace>,
) -> laravel::Result<Json<Vec<BookableSpace>>> {
    let office = has(current.id, PAYMENT_RECORD).await?;
    let rows = bookable_spaces(
        &current.tenant.default_locale,
        false,
        q.space.as_deref(),
        office,
    )
    .await?;
    Ok(Json(rows))
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HoursQuery {
    /// Dal giorno.
    #[param(value_type = NaiveDate)]
    pub from: laravel::time::civil::Date,
    /// Al giorno compreso, al più 62 giorni dopo `from`.
    #[param(value_type = NaiveDate)]
    pub to: laravel::time::civil::Date,
    /// Solo di questo spazio.
    #[param(nullable)]
    pub space_id: Option<Uuid>,
}

/// Una fascia d'apertura di uno spazio in un giorno.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct OpenHours {
    pub space_id: Uuid,
    pub day: NaiveDate,
    /// Inizio e fine in ora locale (`HH:MM`); la giornata intera va da `00:00` a `24:00`.
    pub from: String,
    pub to: String,
    /// Durata di un turno.
    pub slot_minutes: i64,
    /// Posti per turno, se lo spazio è condiviso (un evento coi posti).
    pub capacity: Option<i32>,
    pub all_day: bool,
}

/// Le fasce d'apertura degli spazi prenotabili, giorno per giorno (orario normale, periodi,
/// chiusure e festività), per il calendario della segreteria. Permesso `payment.record`.
#[utoipa::path(get, path = "/bookable-spaces/hours", tag = "bookings", params(HoursQuery), security(("session" = [])),
    responses((status = 200, body = Vec<OpenHours>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un periodo al contrario o più lungo di 62 giorni")))]
pub async fn hours(
    current: CurrentAccount,
    Query(q): Query<HoursQuery>,
) -> laravel::Result<Json<Vec<OpenHours>>> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let (from, to) = (to_naive(q.from), to_naive(q.to));
    if to < from || (to - from).num_days() > 62 {
        return Err(laravel::abort_with(
            laravel::http::StatusCode::BAD_REQUEST,
            "request.invalid",
        ));
    }
    // SQL: gli spazi che si prenotano (come in `Schedule::load`), nell'ordine del nome
    let spaces: Vec<(Uuid,)> = crate::sql::query(
        "select id from space where active and booking_status in ('published', 'hidden')
           and ($1::uuid is null or id = $1) order by name_i18n ->> 'it', id",
    )
    .bind(q.space_id)
    .all()
    .await?;
    let mut out = vec![];
    for (space,) in spaces {
        let schedule = Schedule::load(space, rules_of(space).await?.slot_minutes).await?;
        for day in from.iter_days().take_while(|d| *d <= to) {
            out.extend(schedule.day(day).into_iter().map(|b| OpenHours {
                space_id: space,
                day,
                from: if b.all_day {
                    "00:00".into()
                } else {
                    b.from.format("%H:%M").to_string()
                },
                to: if b.all_day {
                    "24:00".into()
                } else {
                    b.to.format("%H:%M").to_string()
                },
                slot_minutes: b.minutes,
                capacity: b.capacity,
                all_day: b.all_day,
            }));
        }
    }
    Ok(Json(out))
}
