//! Le occorrenze di un'offerta: generate dai calendari o fuori calendario. La logica del registro è
//! in `actions::register`.

use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::{DateTime, Days, NaiveDateTime, Utc};
use laravel::http::{Created, Json};
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::register::{
    Generated, Skipped, Source, may_add, midnight, place, staff_busy, starts, with_type,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Enrollment, Offer};
use crate::permissions::{OCCURRENCE_RECORD, has};
use crate::support::time::{to_naive, to_naive_datetime};

/// Calendario da espandere: id, inizio, minuti, regola, spazio, insegnante.
type Plan = (
    Uuid,
    NaiveDateTime,
    i32,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
);

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct GenerateInput {
    /// Fino a questo giorno compreso; predefinita la fine dell'offerta, o 90 giorni.
    #[schema(value_type = Option<NaiveDate>)]
    pub until: Option<laravel::time::civil::Date>,
}

/// Genera le occorrenze dei calendari dall'inizio dell'offerta (o da oggi). Ripetibile: quelle
/// che ci sono già restano; quelle con spazio o insegnante occupati si saltano e si elencano.
/// Permesso `offer.manage`.
#[utoipa::path(post, path = "/offers/{offer}/occurrences/generate", tag = "register",
    params(("offer" = Uuid, Path)), request_body = GenerateInput, security(("session" = [])),
    responses((status = 200, body = Generated), (status = 404, body = ErrorBody)))]
pub async fn generate(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(g): Valid<GenerateInput>,
) -> laravel::Result<Json<Generated>> {
    crate::actions::register::require_course(&current, offer, Some(current.person_id)).await?;
    let o = Offer::find(offer).await?.ok_or(AppError::NotFound)?;
    let today = crate::tenancy::today().await?;
    let last = o.ends_on.map_or(today + Days::new(90), to_naive);
    let from = midnight(o.starts_on.map_or(today, to_naive));
    let to = midnight(g.until.map_or(last, |until| last.min(to_naive(until))) + Days::new(1));
    // SQL: la durata è un `interval`
    let plans: Vec<Plan> =
        crate::sql::query(
            "select id, dtstart, (extract(epoch from duration) / 60)::int, rrule, space_id, staff_person_id
             from offer_schedule where offer_id = $1",
        )
        .bind(offer).all()
        .await?;
    let mut out = Generated {
        created: 0,
        skipped: vec![],
    };
    for (schedule, dtstart, minutes, rule, space, staff) in plans {
        for start in starts(dtstart, rule.as_deref(), from, to)? {
            let end = start + chrono::Duration::minutes(minutes.into());
            // ogni occorrenza nel suo savepoint: una occupata non ferma le altre
            let made = crate::sql::savepoint(async || {
                place(offer, Source::Schedule(schedule), start, end, space, staff).await
            })
            .await;
            match made {
                Ok(true) => out.created += 1,
                Ok(false) => {}
                Err(e @ (AppError::SpaceBusy | AppError::StaffBusy)) => {
                    out.skipped.push(Skipped {
                        starts_at: start,
                        reason: e.code().into(),
                    });
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    crate::actions::holidays::apply(Some(offer)).await?;
    Ok(Json(out))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ExtraInput {
    /// Inizio, in ora locale.
    #[schema(value_type = NaiveDateTime)]
    pub starts_at: laravel::time::civil::DateTime,
    pub duration_minutes: i32,
    /// Assente = chi la registra, se insegna.
    pub staff_person_id: Option<Uuid>,
    pub space_id: Option<Uuid>,
    /// L'allievo, per le offerte a lezione individuale (obbligatorio lì).
    pub enrollment_id: Option<Uuid>,
}

/// Una lezione fuori calendario: senza orario dell'offerta né assegnazione, per le lezioni
/// estemporanee o per chi non lavora a orari fissi. Occupa insegnante e spazio come le altre.
/// Permesso `occurrence.record`, o l'insegnante che insegna già nell'offerta, per sé.
#[utoipa::path(post, path = "/offers/{offer}/occurrences", tag = "register", params(("offer" = Uuid, Path)),
    request_body = ExtraInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`occurrence.staff_busy`, `space.busy`")))]
pub async fn store(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(x): Valid<ExtraInput>,
) -> laravel::Result<Created<Saved>> {
    if !(5..=600).contains(&x.duration_minutes) {
        return Err(AppError::OccurrenceInvalid("la durata va da 5 a 600 minuti".into()).into());
    }
    let delivery: Option<String> = with_type(offer)
        .select(["t.delivery"])
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let individual = delivery.as_deref() == Some("individual");
    let staff = match x.staff_person_id {
        Some(s) => Some(s),
        None if !has(current.id, OCCURRENCE_RECORD).await? => Some(current.person_id),
        None => None,
    };
    may_add(&current, offer, staff).await?;
    if let Some(e) = x.enrollment_id {
        let ours = Enrollment::query()
            .filter(Enrollment::id.eq(e) & Enrollment::offer_id.eq(offer))
            .exists()
            .await?;
        if !ours {
            return Err(
                AppError::OccurrenceInvalid("l'iscrizione non è di questa offerta".into()).into(),
            );
        }
    } else if individual {
        return Err(AppError::OccurrenceInvalid(
            "per una lezione individuale serve l'allievo".into(),
        )
        .into());
    }
    // SQL: inizio e fine dall'ora locale con `at time zone` del database, anche la notte del cambio d'ora
    let (id, start, end): (Uuid, DateTime<Utc>, DateTime<Utc>) = crate::sql::query(
        "insert into occurrence (offer_id, origin, starts_at, ends_at, staff_person_id, space_id, enrollment_id)
         values ($1, 'extra', ($2::timestamp at time zone 'Europe/Rome') at time zone 'UTC',
                 (($2::timestamp + make_interval(mins => $3)) at time zone 'Europe/Rome') at time zone 'UTC', $4, $5, $6)
         returning id, starts_at at time zone 'UTC', ends_at at time zone 'UTC'",
    )
    .bind(offer)
    .bind(to_naive_datetime(x.starts_at))
    .bind(x.duration_minutes)
    .bind(staff)
    .bind(x.space_id)
    .bind(x.enrollment_id).one()
    .await
    .map_err(staff_busy)?;
    if let Some(space) = x.space_id {
        crate::actions::spaces::occupy(space, start, end, "occurrence", id).await?;
    }
    Ok(Created(Saved { id }))
}
