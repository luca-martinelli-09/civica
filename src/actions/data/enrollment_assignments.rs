//! Le query di `http::handlers::enrollment_assignments`.

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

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
    /// Il giorno da cui vale l'assegnazione; assente = il giorno della prima lezione, o oggi.
    #[serde(default)]
    #[schema(value_type = Option<chrono::NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
}

/// Le assegnazioni dell'iscrizione, dalla più recente, coi nomi degli spazi nella lingua data.
pub async fn list(enrollment: Uuid, locale: &str) -> laravel::Result<Vec<StaffAssignment>> {
    // SQL: join con persona e spazio, nome dal jsonb della lingua e orario `timestamp` del contratto (chrono)
    crate::sql::query(
        "select a.id, a.staff_person_id, concat_ws(' ', p.first_name, p.last_name) as staff_name, a.space_id,
                coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it') as space_name, a.dtstart,
                a.duration_minutes, a.rrule, a.valid_from, a.valid_to
         from assignment a
         join person p on p.tenant_id = a.tenant_id and p.id = a.staff_person_id
         left join space s on s.tenant_id = a.tenant_id and s.id = a.space_id
         where a.enrollment_id = $1 order by a.valid_from desc, a.created_at desc",
    )
    .bind(enrollment)
    .bind(locale)
    .all()
    .await
}

/// Toglie le lezioni non registrate delle assegnazioni da `from` in poi; restituisce le tolte.
pub async fn drop_future(assignments: &[Uuid], from: DateTime<Utc>) -> laravel::Result<Vec<Uuid>> {
    // SQL: `delete … returning`, le lezioni tolte liberano poi il loro spazio
    crate::sql::query(
        "delete from occurrence where assignment_id = any($1) and starts_at >= $2 and state is null returning id",
    )
    .bind(assignments)
    .bind(from)
    .scalar_all()
    .await
}

/// Crea l'assegnazione dal giorno dato; restituisce il suo id.
pub async fn insert(
    enrollment: Uuid,
    a: &AssignmentInput,
    dtstart: Option<NaiveDateTime>,
    rrule: Option<&str>,
    from_day: NaiveDate,
    account: Uuid,
) -> laravel::Result<Uuid> {
    // SQL: insert con `returning id`
    crate::sql::query(
        "insert into assignment (enrollment_id, staff_person_id, space_id, dtstart, duration_minutes, rrule, valid_from,
                                 created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8) returning id",
    )
    .bind(enrollment)
    .bind(a.staff_person_id)
    .bind(a.space_id)
    .bind(dtstart)
    .bind(a.duration_minutes)
    .bind(rrule)
    .bind(from_day)
    .bind(account)
    .scalar_one()
    .await
}
