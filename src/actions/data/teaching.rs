//! Le query di `http::handlers::teaching`.

use chrono::NaiveDateTime;
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::models::Enrollment;
use crate::sql::Fetch as _;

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

/// Gli allievi assegnati alla persona (assegnazioni in corso), prima quelli senza orario.
pub async fn pupils(person_id: Uuid, locale: &str) -> laravel::Result<Vec<TaughtPupil>> {
    // SQL: la durata è un `interval` e l'orario un `timestamp` del contratto (chrono), che il
    // query builder non legge
    crate::sql::query(
        "select e.id as enrollment_id, o.id as offer_id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it', o.code) as offer_name,
                concat_ws(' ', p.first_name, p.last_name) as person_name, a.dtstart,
                a.duration_minutes, a.rrule
         from assignment a
         join enrollment e on e.tenant_id = a.tenant_id and e.id = a.enrollment_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         where a.staff_person_id = $1 and a.valid_to is null and e.status = any($3)
         order by a.dtstart is not null, p.last_name, p.first_name",
    )
    .bind(person_id)
    .bind(locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .all()
    .await
}

/// I corsi collettivi di cui la persona è insegnante, con iscritti e calendari.
pub async fn courses(person_id: Uuid, locale: &str) -> laravel::Result<Vec<TaughtCourse>> {
    let enrolled = db::table("enrollment as e")
        .select([col("*").count()])
        .filter(col("e.offer_id").eq(col("o.id")) & col("e.status").is_in(Enrollment::ATTENDING));
    let schedules = db::table("offer_schedule as c")
        .select([col("*").count()])
        .filter(col("c.offer_id").eq(col("o.id")));
    db::table("offer_teacher as t")
        .join("offer as o", col("o.id").eq(col("t.offer_id")))
        .select(["o.id as offer_id"])
        .add_select([
            db::raw!("coalesce(o.name_i18n ->> {locale}, o.name_i18n ->> 'it', o.code)")
                .alias("offer_name"),
        ])
        .add_select([enrolled.alias("enrolled"), schedules.alias("schedules")])
        .filter(col("t.person_id").eq(person_id) & col("o.deleted_at").is_null())
        .order_by("offer_name")
        .get()
        .await
}
