//! Chi insegna anche senza orario: gli insegnanti di un corso collettivo e, nei corsi individuali,
//! gli allievi assegnati senza orario. L'insegnante vede i suoi allievi e i suoi corsi e ne mette
//! l'orario da sé (`assignments::assign`, `register::add_schedule`).

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDateTime;
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Enrollment, OfferPolicy};
use crate::permissions::{OFFER_MANAGE, has};

/// `offer.manage`, o l'insegnante del corso che lavora per sé (orari, lezioni dal calendario).
pub(crate) async fn require_course(
    current: &CurrentAccount,
    offer: Uuid,
    staff: Option<Uuid>,
) -> Result<(), AppError> {
    if has(current.id, OFFER_MANAGE).await? {
        return Ok(());
    }
    let teaches = db::table("offer_teacher")
        .filter(col("offer_id").eq(offer) & col("person_id").eq(current.person_id))
        .exists()
        .await?;
    if teaches && staff == Some(current.person_id) {
        Ok(())
    } else {
        Err(AppError::Forbidden(OFFER_MANAGE))
    }
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct Teacher {
    pub person_id: Uuid,
    pub name: String,
}

/// Gli insegnanti del corso. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/teachers", tag = "register", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Teacher>)))]
pub async fn teachers(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<Teacher>>, AppError> {
    current.authorize(OfferPolicy::view_any, ()).await?;
    let rows = db::table("offer_teacher as t")
        .join("person as p", col("p.id").eq(col("t.person_id")))
        .select(["p.id as person_id"])
        .add_select([db::raw!("concat_ws(' ', p.first_name, p.last_name)").alias("name")])
        .filter(col("t.offer_id").eq(offer))
        .order_by("p.last_name")
        .order_by("p.first_name")
        .get()
        .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TeachersInput {
    pub person_ids: Vec<Uuid>,
}

/// Sostituisce gli insegnanti del corso: tengono le lezioni del corso (tutti gli iscritti fra
/// presenti e assenti) e ne possono mettere l'orario. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/teachers", tag = "register", params(("offer" = Uuid, Path)),
    request_body = TeachersInput, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn set_teachers(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(t): Json<TeachersInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(OfferPolicy::manage, ()).await?;
    db::table("offer_teacher")
        .filter(col("offer_id").eq(offer) & col("person_id").is_not_in(&t.person_ids))
        .delete()
        .await?;
    if !t.person_ids.is_empty() {
        // quelli che ci sono già restano (`on conflict do nothing`)
        let rows: Vec<_> = t
            .person_ids
            .iter()
            .map(|person| values! { offer_id: offer, person_id: *person })
            .collect();
        db::table("offer_teacher")
            .insert_or_ignore(rows)
            .await
            .map_err(|e| match crate::sql::is_foreign_key_violation(&e) {
                true => AppError::NotFound,
                false => e.into(),
            })?;
    }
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

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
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
pub async fn mine(current: CurrentAccount) -> Result<Json<Teaching>, AppError> {
    let locale = &current.tenant.default_locale;
    // SQL: la durata è un `interval` e l'orario un `timestamp` del contratto (chrono), che il
    // query builder non legge
    let pupils = crate::sql::query(
        "select e.id as enrollment_id, o.id as offer_id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it', o.code) as offer_name,
                concat_ws(' ', p.first_name, p.last_name) as person_name, a.dtstart,
                (extract(epoch from a.duration) / 60)::int as duration_minutes, a.rrule
         from assignment a
         join enrollment e on e.tenant_id = a.tenant_id and e.id = a.enrollment_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         where a.staff_person_id = $1 and a.valid_to is null and e.status = any($3)
         order by a.dtstart is not null, p.last_name, p.first_name",
    )
    .bind(current.person_id)
    .bind(locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .all()
    .await?;
    let enrolled = db::table("enrollment as e")
        .select([col("*").count()])
        .filter(col("e.offer_id").eq(col("o.id")) & col("e.status").is_in(Enrollment::ATTENDING));
    let schedules = db::table("offer_schedule as c")
        .select([col("*").count()])
        .filter(col("c.offer_id").eq(col("o.id")));
    let courses = db::table("offer_teacher as t")
        .join("offer as o", col("o.id").eq(col("t.offer_id")))
        .select(["o.id as offer_id"])
        .add_select([
            db::raw!("coalesce(o.name_i18n ->> {locale}, o.name_i18n ->> 'it', o.code)")
                .alias("offer_name"),
        ])
        .add_select([enrolled.alias("enrolled"), schedules.alias("schedules")])
        .filter(col("t.person_id").eq(current.person_id) & col("o.deleted_at").is_null())
        .order_by("offer_name")
        .get()
        .await?;
    Ok(Json(Teaching {
        person_id: current.person_id,
        pupils,
        courses,
    }))
}
