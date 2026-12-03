//! Assegnazioni delle lezioni individuali (analisi §5.8, §17.7): l'iscrizione ha un insegnante,
//! un orario fisso e un'aula da una data; uno spostamento chiude l'assegnazione corrente, toglie
//! le sue lezioni future non registrate e ne genera di nuove, così lo storico resta. Chi insegna a
//! chi lo sceglie la segreteria.

use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::{Days, Duration, NaiveDate, NaiveDateTime};
use laravel::http::{Created, Json};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::register::{Generated, Skipped, Source, midnight};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Assignment, Enrollment, EnrollmentPolicy, Offer};
use crate::permissions::ASSIGNMENT_WRITE;
use crate::support::time::{from_naive, to_naive, to_naive_datetime};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StaffAssignment {
    pub id: Uuid,
    pub staff_person_id: Uuid,
    pub staff_name: String,
    pub space_id: Option<Uuid>,
    pub space_name: Option<String>,
    /// Assente = solo l'insegnante, l'orario lo mette lui.
    pub dtstart: Option<NaiveDateTime>,
    pub duration_minutes: Option<i32>,
    pub rrule: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
}

/// Le assegnazioni di un'iscrizione, dalla più recente: la prima senza fine è quella in corso.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/{enrollment}/assignments", tag = "register", params(("enrollment" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<StaffAssignment>)))]
pub async fn index(
    current: CurrentAccount,
    Params(enrollment): Params<Uuid>,
) -> laravel::Result<Json<Vec<StaffAssignment>>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    // SQL: la durata è un `interval` e l'orario un `timestamp` del contratto (chrono)
    let rows = crate::sql::query(
        "select a.id, a.staff_person_id, concat_ws(' ', p.first_name, p.last_name) as staff_name, a.space_id,
                coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it') as space_name, a.dtstart,
                (extract(epoch from a.duration) / 60)::int as duration_minutes, a.rrule, a.valid_from, a.valid_to
         from assignment a
         join person p on p.tenant_id = a.tenant_id and p.id = a.staff_person_id
         left join space s on s.tenant_id = a.tenant_id and s.id = a.space_id
         where a.enrollment_id = $1 order by a.valid_from desc, a.created_at desc",
    )
    .bind(enrollment)
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AssignmentInput {
    pub staff_person_id: Uuid,
    pub space_id: Option<Uuid>,
    /// Prima lezione, in ora locale; assente = solo l'insegnante, senza lezioni (l'orario si mette
    /// dopo, anche dall'insegnante).
    #[schema(value_type = Option<NaiveDateTime>)]
    pub dtstart: Option<laravel::time::civil::DateTime>,
    pub duration_minutes: Option<i32>,
    /// Es. `FREQ=WEEKLY;BYDAY=MO`; vuota = una lezione sola.
    pub rrule: Option<String>,
}

/// Assegna l'iscrizione, o la sposta dalla data della prima lezione: l'assegnazione corrente si
/// chiude il giorno prima e le sue lezioni da lì in poi, se non registrate, si tolgono. Le nuove
/// lezioni arrivano fino alla fine dell'offerta (o 90 giorni). Senza orario vale da oggi e non
/// crea lezioni. Permesso `assignment.write`, o l'insegnante dell'assegnazione in corso che mette
/// l'orario a sé stesso.
#[utoipa::path(post, path = "/enrollments/{enrollment}/assignments", tag = "register", params(("enrollment" = Uuid, Path)),
    request_body = AssignmentInput, security(("session" = [])),
    responses((status = 201, body = Generated),
              (status = 400, body = ErrorBody, description = "`assignment.staff_mismatch`, `occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(enrollment): Params<Uuid>,
    Valid(a): Valid<AssignmentInput>,
) -> laravel::Result<Created<Generated>> {
    let dtstart = a.dtstart.map(to_naive_datetime);
    let timing = match (dtstart, a.duration_minutes) {
        (Some(start), Some(minutes)) if minutes > 0 => Some((start, minutes)),
        (None, None) => None,
        _ => return Err(AppError::OccurrenceInvalid("orario e durata".into()).into()),
    };
    if !crate::permissions::has(current.id, ASSIGNMENT_WRITE).await? {
        // l'insegnante mette l'orario ai suoi allievi, non li passa ad altri
        let mine = Assignment::query()
            .filter(Assignment::enrollment_id.eq(enrollment) & Assignment::valid_to.is_null())
            .filter(Assignment::staff_person_id.eq(current.person_id))
            .exists()
            .await?;
        if !mine || a.staff_person_id != current.person_id {
            return Err(AppError::Forbidden(ASSIGNMENT_WRITE).into());
        }
    }
    let from_day = match timing {
        Some((start, _)) => start.date(),
        None => crate::tenancy::today().await?,
    };
    let offer = Enrollment::query()
        .filter(Enrollment::id.eq(enrollment))
        .value(Enrollment::offer_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let ends_on = Offer::query()
        .filter(Offer::id.eq(offer))
        .value(Offer::ends_on)
        .await?
        .flatten();
    let from = midnight(from_day);
    let to = midnight(ends_on.map_or(from_day + Days::new(90), to_naive) + Days::new(1));
    let starts = match timing {
        Some((start, _)) => crate::actions::register::starts(start, a.rrule.as_deref(), from, to)?,
        None => vec![],
    };

    // le assegnazioni toccate perdono le lezioni future non registrate; quella in corso si chiude
    // il giorno prima, quelle che partivano dopo spariscono
    let day = from_naive(from_day);
    let touched = Assignment::query()
        .filter(Assignment::enrollment_id.eq(enrollment))
        .filter(Assignment::valid_to.is_null() | Assignment::valid_to.ge(day))
        .lock_for_update()
        .pluck(Assignment::id)
        .await?;
    // SQL: `delete … returning`, le lezioni tolte liberano poi il loro spazio
    let dropped: Vec<Uuid> = crate::sql::query(
        "delete from occurrence where assignment_id = any($1) and starts_at >= $2 and state is null returning id",
    )
    .bind(&touched)
    .bind(from).scalar_all()
    .await?;
    for o in dropped {
        crate::actions::spaces::release("occurrence", o).await?;
    }
    update!(Assignment::query().filter(
        Assignment::id.is_in(touched.clone()) & Assignment::valid_from.lt(day)
    ) {
        valid_to: from_naive(from_day - Days::new(1)),
    })
    .await?;
    Assignment::query()
        .filter(Assignment::id.is_in(touched) & Assignment::valid_from.ge(day))
        .delete()
        .await?;

    // SQL: la durata è un `interval`, che i modelli e il query builder non scrivono
    let id: Uuid = crate::sql::query(
        "insert into assignment (enrollment_id, staff_person_id, space_id, dtstart, duration, rrule, valid_from,
                                 created_by_account_id)
         values ($1, $2, $3, $4, make_interval(mins => $5), $6, $7, $8) returning id",
    )
    .bind(enrollment)
    .bind(a.staff_person_id)
    .bind(a.space_id)
    .bind(dtstart)
    .bind(a.duration_minutes)
    .bind(a.rrule.as_deref().map(str::trim).filter(|r| !r.is_empty() && timing.is_some()))
    .bind(from_day)
    .bind(current.id).scalar_one()
    .await?;
    let mut out = Generated {
        created: 0,
        skipped: vec![],
    };
    for start in starts {
        let end = start + Duration::minutes(timing.map_or(0, |(_, m)| m).into());
        let placed = crate::sql::savepoint(async || {
            crate::actions::register::place(
                offer,
                Source::Assignment(id),
                start,
                end,
                a.space_id,
                Some(a.staff_person_id),
            )
            .await
        })
        .await;
        match placed {
            Ok(made) => {
                out.created += usize::from(made);
            }
            Err(e @ (AppError::SpaceBusy | AppError::StaffBusy)) => {
                out.skipped.push(Skipped {
                    starts_at: start,
                    reason: e.code().into(),
                });
            }
            Err(e) => return Err(e.into()),
        }
    }
    crate::actions::holidays::apply(Some(offer)).await?;
    Ok(Created(out))
}
