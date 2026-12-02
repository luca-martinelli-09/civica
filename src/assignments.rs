//! Assegnazioni delle lezioni individuali (analisi §5.8, §17.7): l'iscrizione ha un insegnante,
//! un orario fisso e un'aula da una data; uno spostamento chiude l'assegnazione corrente, toglie
//! le sue lezioni future non registrate e ne genera di nuove, così lo storico resta. Chi insegna a
//! chi lo sceglie la segreteria.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Acquire;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{ASSIGNMENT_WRITE, PERSON_READ};
use crate::register::{Generated, Skipped, Source};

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
#[utoipa::path(get, path = "/enrollments/{id}/assignments", tag = "register", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<StaffAssignment>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(enrollment): Path<Uuid>,
) -> Result<Json<Vec<StaffAssignment>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select a.id, a.staff_person_id, concat_ws(' ', p.first_name, p.last_name) as staff_name, a.space_id,
                coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it') as space_name, a.dtstart,
                (extract(epoch from a.duration) / 60)::int as duration_minutes, a.rrule, a.valid_from, a.valid_to
         from assignment a
         join person p on p.tenant_id = a.tenant_id and p.id = a.staff_person_id
         left join space s on s.tenant_id = a.tenant_id and s.id = a.space_id
         where a.enrollment_id = $1 order by a.valid_from desc, a.created_at desc",
    )
    .bind(enrollment)
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AssignmentInput {
    pub staff_person_id: Uuid,
    pub space_id: Option<Uuid>,
    /// Prima lezione, in ora locale; assente = solo l'insegnante, senza lezioni (l'orario si mette
    /// dopo, anche dall'insegnante).
    pub dtstart: Option<NaiveDateTime>,
    pub duration_minutes: Option<i32>,
    /// Es. `FREQ=WEEKLY;BYDAY=MO`; vuota = una lezione sola.
    pub rrule: Option<String>,
}

/// Assegna l'iscrizione, o la sposta dalla data della prima lezione: l'assegnazione corrente si
/// chiude il giorno prima e le sue lezioni da lì in poi, se non registrate, si tolgono. Le nuove
/// lezioni arrivano fino alla fine dell'offerta (o 90 giorni). Senza orario vale da oggi e non
/// crea lezioni. Permesso `assignment.write`, o l'insegnante dell'assegnazione in corso che mette
/// l'orario a sé stesso.
#[utoipa::path(post, path = "/enrollments/{id}/assignments", tag = "register", params(("id" = Uuid, Path)),
    request_body = AssignmentInput, security(("session" = [])),
    responses((status = 201, body = Generated),
              (status = 400, body = ErrorBody, description = "`assignment.staff_mismatch`, `occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn assign(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(enrollment): Path<Uuid>,
    Json(a): Json<AssignmentInput>,
) -> Result<(StatusCode, Json<Generated>), AppError> {
    let timing = match (a.dtstart, a.duration_minutes) {
        (Some(start), Some(minutes)) if minutes > 0 => Some((start, minutes)),
        (None, None) => None,
        _ => return Err(AppError::OccurrenceInvalid("orario e durata".into())),
    };
    let mut tx = current.begin(&state.pool).await?;
    if !crate::permissions::has(&mut tx, current.id, ASSIGNMENT_WRITE).await? {
        // l'insegnante mette l'orario ai suoi allievi, non li passa ad altri
        let mine: bool = sqlx::query_scalar(
            "select exists (select 1 from assignment where enrollment_id = $1 and valid_to is null and staff_person_id = $2)",
        )
        .bind(enrollment)
        .bind(current.person_id)
        .fetch_one(&mut *tx)
        .await?;
        if !mine || a.staff_person_id != current.person_id {
            return Err(AppError::Forbidden(ASSIGNMENT_WRITE));
        }
    }
    let from_day = match timing {
        Some((start, _)) => start.date(),
        None => crate::tenancy::today(&mut tx).await?,
    };
    let (offer, from, to): (Uuid, DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
        "select e.offer_id, ($2::date)::timestamp at time zone 'Europe/Rome',
                (coalesce(o.ends_on, $2::date + 90) + 1)::timestamp at time zone 'Europe/Rome'
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id where e.id = $1",
    )
    .bind(enrollment)
    .bind(from_day)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let starts = match timing {
        Some((start, _)) => crate::register::starts(start, a.rrule.as_deref(), from, to)?,
        None => vec![],
    };

    // le assegnazioni toccate perdono le lezioni future non registrate; quella in corso si chiude
    // il giorno prima, quelle che partivano dopo spariscono
    let touched: Vec<Uuid> = sqlx::query_scalar(
        "select id from assignment where enrollment_id = $1 and (valid_to is null or valid_to >= $2) for update",
    )
    .bind(enrollment)
    .bind(from_day)
    .fetch_all(&mut *tx)
    .await?;
    let dropped: Vec<Uuid> = sqlx::query_scalar(
        "delete from occurrence where assignment_id = any($1) and starts_at >= $2 and state is null returning id",
    )
    .bind(&touched)
    .bind(from)
    .fetch_all(&mut *tx)
    .await?;
    for o in dropped {
        crate::spaces::release(&mut tx, "occurrence", o).await?;
    }
    sqlx::query(
        "update assignment set valid_to = $2::date - 1 where id = any($1) and valid_from < $2",
    )
    .bind(&touched)
    .bind(from_day)
    .execute(&mut *tx)
    .await?;
    sqlx::query("delete from assignment where id = any($1) and valid_from >= $2")
        .bind(&touched)
        .bind(from_day)
        .execute(&mut *tx)
        .await?;

    let id: Uuid = sqlx::query_scalar(
        "insert into assignment (enrollment_id, staff_person_id, space_id, dtstart, duration, rrule, valid_from,
                                 created_by_account_id)
         values ($1, $2, $3, $4, make_interval(mins => $5), $6, $7, $8) returning id",
    )
    .bind(enrollment)
    .bind(a.staff_person_id)
    .bind(a.space_id)
    .bind(a.dtstart)
    .bind(a.duration_minutes)
    .bind(a.rrule.as_deref().map(str::trim).filter(|r| !r.is_empty() && timing.is_some()))
    .bind(from_day)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    let mut out = Generated {
        created: 0,
        skipped: vec![],
    };
    for start in starts {
        let end = start + Duration::minutes(timing.map_or(0, |(_, m)| m).into());
        let mut sp = tx.begin().await?;
        match crate::register::place(
            &mut sp,
            offer,
            Source::Assignment(id),
            start,
            end,
            a.space_id,
            Some(a.staff_person_id),
        )
        .await
        {
            Ok(made) => {
                sp.commit().await?;
                out.created += usize::from(made);
            }
            Err(e @ (AppError::SpaceBusy | AppError::StaffBusy)) => {
                sp.rollback().await?;
                out.skipped.push(Skipped {
                    starts_at: start,
                    reason: e.code().into(),
                });
            }
            Err(e) => return Err(e),
        }
    }
    crate::holidays::apply(&mut tx, Some(offer)).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}
