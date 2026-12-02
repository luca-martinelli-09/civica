//! Chi insegna anche senza orario: gli insegnanti di un corso collettivo e, nei corsi individuali,
//! gli allievi assegnati senza orario. L'insegnante vede i suoi allievi e i suoi corsi e ne mette
//! l'orario da sé (`assignments::assign`, `register::add_schedule`).

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{OFFER_MANAGE, PERSON_READ, has};

/// `offer.manage`, o l'insegnante del corso che lavora per sé (orari, lezioni dal calendario).
pub(crate) async fn require_course(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    offer: Uuid,
    staff: Option<Uuid>,
) -> Result<(), AppError> {
    if has(&mut *conn, current.id, OFFER_MANAGE).await? {
        return Ok(());
    }
    let teaches: bool = sqlx::query_scalar(
        "select exists (select 1 from offer_teacher where offer_id = $1 and person_id = $2)",
    )
    .bind(offer)
    .bind(current.person_id)
    .fetch_one(conn)
    .await?;
    if teaches && staff == Some(current.person_id) {
        Ok(())
    } else {
        Err(AppError::Forbidden(OFFER_MANAGE))
    }
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Teacher {
    pub person_id: Uuid,
    pub name: String,
}

/// Gli insegnanti del corso. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{id}/teachers", tag = "register", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Teacher>)))]
pub async fn teachers(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<Teacher>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select p.id as person_id, concat_ws(' ', p.first_name, p.last_name) as name
         from offer_teacher t join person p on p.tenant_id = t.tenant_id and p.id = t.person_id
         where t.offer_id = $1 order by p.last_name, p.first_name",
    )
    .bind(offer)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TeachersInput {
    pub person_ids: Vec<Uuid>,
}

/// Sostituisce gli insegnanti del corso: tengono le lezioni del corso (tutti gli iscritti fra
/// presenti e assenti) e ne possono mettere l'orario. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{id}/teachers", tag = "register", params(("id" = Uuid, Path)),
    request_body = TeachersInput, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn set_teachers(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(t): Json<TeachersInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    sqlx::query("delete from offer_teacher where offer_id = $1 and person_id <> all($2)")
        .bind(offer)
        .bind(&t.person_ids)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "insert into offer_teacher (offer_id, person_id) select $1, unnest($2::uuid[]) on conflict do nothing",
    )
    .bind(offer)
    .bind(&t.person_ids)
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TaughtPupil {
    pub enrollment_id: Uuid,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub person_name: String,
    /// Assente = l'orario è ancora da mettere.
    pub dtstart: Option<NaiveDateTime>,
    pub duration_minutes: Option<i32>,
    pub rrule: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TaughtCourse {
    pub offer_id: Uuid,
    pub offer_name: String,
    pub enrolled: i64,
    /// Calendari del corso: 0 = l'orario è ancora da mettere.
    pub schedules: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Teaching {
    /// Chi insegna: la persona dell'account.
    pub person_id: Uuid,
    pub pupils: Vec<TaughtPupil>,
    pub courses: Vec<TaughtCourse>,
}

/// I miei allievi (assegnazioni in corso) e i miei corsi collettivi, con il loro orario se c'è.
/// Basta l'accesso: ognuno vede solo i propri.
#[utoipa::path(get, path = "/teaching", tag = "register", security(("session" = [])),
    responses((status = 200, body = Teaching)))]
pub async fn mine(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Teaching>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let locale = &current.tenant.default_locale;
    let pupils = sqlx::query_as(
        "select e.id as enrollment_id, o.id as offer_id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it', o.code) as offer_name,
                concat_ws(' ', p.first_name, p.last_name) as person_name, a.dtstart,
                (extract(epoch from a.duration) / 60)::int as duration_minutes, a.rrule
         from assignment a
         join enrollment e on e.tenant_id = a.tenant_id and e.id = a.enrollment_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         where a.staff_person_id = $1 and a.valid_to is null and e.status in ('active', 'trial', 'suspended')
         order by a.dtstart is not null, p.last_name, p.first_name",
    )
    .bind(current.person_id)
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    let courses = sqlx::query_as(
        "select o.id as offer_id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it', o.code) as offer_name,
                (select count(*) from enrollment e where e.offer_id = o.id and e.status in ('active', 'trial', 'suspended')) as enrolled,
                (select count(*) from offer_schedule c where c.offer_id = o.id) as schedules
         from offer_teacher t join offer o on o.tenant_id = t.tenant_id and o.id = t.offer_id
         where t.person_id = $1 and o.deleted_at is null order by offer_name",
    )
    .bind(current.person_id)
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Teaching {
        person_id: current.person_id,
        pupils,
        courses,
    }))
}
