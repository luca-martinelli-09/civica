//! Le query di `http::handlers::teaching`.

use chrono::NaiveDateTime;
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::offers::Teacher;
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

/// Le offerte in cui la persona insegna: nello staff, fra gli insegnanti, in un orario, con un
/// allievo assegnato oggi o con una lezione sua.
pub async fn offers(person_id: Uuid) -> laravel::Result<Vec<Uuid>> {
    // SQL: `union` di cinque tabelle
    crate::sql::query(
        "select offer_id from offer_staff where person_id = $1
         union select offer_id from offer_teacher where person_id = $1
         union select offer_id from offer_schedule where staff_person_id = $1
         union select offer_id from occurrence where staff_person_id = $1 and active
                 and ends_at >= (now() at time zone 'utc') - interval '60 days'
         union select e.offer_id from assignment a join enrollment e on e.tenant_id = a.tenant_id and e.id = a.enrollment_id
         where a.staff_person_id = $1
           and (a.valid_to is null or a.valid_to >= (now() at time zone 'Europe/Rome')::date)",
    )
    .bind(person_id)
    .scalar_all()
    .await
}

/// La persona è fra gli insegnanti di questo corso, che non è a lezione individuale.
pub async fn leads_group(offer: Uuid, person_id: Uuid) -> laravel::Result<bool> {
    // SQL: `exists` col tipo dell'offerta, che può mancare
    crate::sql::query(
        "select exists (select 1 from offer_teacher t
                        join offer o on o.tenant_id = t.tenant_id and o.id = t.offer_id
                        left join offer_type k on k.tenant_id = o.tenant_id and k.id = o.offer_type_id
                        where t.offer_id = $1 and t.person_id = $2 and k.delivery is distinct from 'individual')",
    )
    .bind(offer)
    .bind(person_id)
    .scalar_one()
    .await
}

/// Ha avuto incarichi e sono tutti finiti: le lezioni che gli erano rimaste non sono più sue. Chi non
/// ne ha mai avuti insegna perché assegnato a un corso.
pub async fn left(person_id: Uuid) -> laravel::Result<bool> {
    // SQL: aggregato col giorno italiano
    crate::sql::query(
        "select coalesce(bool_and(valid_to < (now() at time zone 'Europe/Rome')::date), false)
         from engagement where person_id = $1",
    )
    .bind(person_id)
    .scalar_one()
    .await
}

/// Chi può insegnare: chi ha un incarico in corso o insegna già in un corso, per cognome e nome.
pub async fn teachers() -> laravel::Result<Vec<Teacher>> {
    // SQL: `union` di chi ha un incarico, un corso o un allievo
    let rows: Vec<(Uuid, String)> = crate::sql::query(
        "select p.id, concat_ws(' ', p.first_name, p.last_name) from person p
         where p.id in (
             select person_id from engagement
             where valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date
             union select person_id from offer_teacher
             union select staff_person_id from assignment where valid_to is null)
         order by p.last_name, p.first_name",
    )
    .all()
    .await?;
    Ok(rows
        .into_iter()
        .map(|(person_id, name)| Teacher { person_id, name })
        .collect())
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
