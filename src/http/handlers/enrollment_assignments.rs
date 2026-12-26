//! Assegnazioni delle lezioni individuali (analisi §5.8, §17.7): l'iscrizione ha un insegnante,
//! un orario fisso e un'aula da una data; uno spostamento chiude l'assegnazione corrente, toglie
//! le sue lezioni future non registrate e ne genera di nuove, così lo storico resta. Chi insegna a
//! chi lo sceglie la segreteria.

use crate::http::Valid;
use chrono::{Days, Duration};
use laravel::http::{Created, Json};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::data::enrollment_assignments::{AssignmentInput, StaffAssignment};
use crate::actions::register::{Generated, Skipped, Source, midnight};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Assignment, Enrollment, Offer, OfferPolicy};
use crate::permissions::ASSIGNMENT_WRITE;
use crate::support::time::{from_naive, to_naive, to_naive_datetime};

/// Le assegnazioni di un'iscrizione, dalla più recente: la prima senza fine è quella in corso.
/// Permesso `person.read` o `offer.read`.
#[utoipa::path(get, path = "/enrollments/{enrollment}/assignments", tag = "register", params(("enrollment" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<StaffAssignment>)))]
pub async fn index(
    current: CurrentAccount,
    enrollment: crate::models::Enrollment,
) -> laravel::Result<Json<Vec<StaffAssignment>>> {
    current
        .authorize(OfferPolicy::view, &enrollment.offer_id)
        .await?;
    let enrollment = enrollment.id;
    let rows = crate::actions::data::enrollment_assignments::list(
        enrollment,
        &current.tenant.default_locale,
    )
    .await?;
    Ok(Json(rows))
}

/// Assegna l'iscrizione, o la sposta dalla data della prima lezione: l'assegnazione corrente si
/// chiude il giorno prima e le sue lezioni da lì in poi, se non registrate, si tolgono. Le nuove
/// lezioni arrivano fino alla fine dell'offerta (o 90 giorni). Senza orario vale da oggi (o dal
/// giorno dato) e non crea lezioni. Permesso `assignment.write`, o l'insegnante dell'assegnazione in corso che mette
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
    if !crate::permissions::has(current.id, ASSIGNMENT_WRITE).await? {
        // l'insegnante mette l'orario ai suoi allievi, non li passa ad altri
        Assignment::query()
            .filter(Assignment::enrollment_id.eq(enrollment) & Assignment::valid_to.is_null())
            .filter(Assignment::staff_person_id.eq(current.person_id))
            .first()
            .await?
            .filter(|_| a.staff_person_id == current.person_id)
            .ok_or(AppError::Forbidden(ASSIGNMENT_WRITE))?;
        // e solo dal giorno in cui non c'è un altro insegnante, che perderebbe le sue lezioni
        let day = match (a.valid_from, a.dtstart) {
            (Some(day), _) => to_naive(day),
            (None, Some(start)) => to_naive_datetime(start).date(),
            (None, None) => crate::tenancy::today().await?,
        };
        let others = Assignment::query()
            .filter(Assignment::enrollment_id.eq(enrollment))
            .filter(Assignment::staff_person_id.ne(current.person_id))
            .filter(Assignment::valid_to.is_null() | Assignment::valid_to.ge(from_naive(day)))
            .exists()
            .await?;
        if others {
            return Err(AppError::Forbidden(ASSIGNMENT_WRITE).into());
        }
    }
    Ok(Created(assign(&current, enrollment, &a).await?))
}

/// Assegna l'iscrizione (vedi `store`, senza il controllo del permesso); lo usa anche
/// l'assegnazione in blocco.
pub(crate) async fn assign(
    current: &CurrentAccount,
    enrollment: Uuid,
    a: &AssignmentInput,
) -> Result<Generated, AppError> {
    let dtstart = a.dtstart.map(to_naive_datetime);
    let timing = match (dtstart, a.duration_minutes) {
        (Some(start), Some(minutes)) if minutes > 0 => Some((start, minutes)),
        (None, None) => None,
        _ => return Err(AppError::OccurrenceInvalid("orario e durata".into())),
    };
    let from_day = match (a.valid_from, timing) {
        (Some(day), _) => to_naive(day),
        (None, Some((start, _))) => start.date(),
        (None, None) => crate::tenancy::today().await?,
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
    let dropped = crate::actions::data::enrollment_assignments::drop_future(&touched, from).await?;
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

    let id = crate::actions::data::enrollment_assignments::insert(
        enrollment,
        a,
        dtstart,
        a.rrule
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty() && timing.is_some()),
        from_day,
        current.id,
    )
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
            Err(e) => return Err(e),
        }
    }
    crate::actions::holidays::apply(Some(offer)).await?;
    Ok(out)
}
