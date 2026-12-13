//! Le query di `http::handlers::portal_document_requests`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::document_requests::{DocumentRequest, ROWS};
use crate::sql::Fetch as _;

/// Un'iscrizione per cui si può chiedere l'attestato.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RequestableEnrollment {
    pub enrollment_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub offer_name: String,
}

/// Le iscrizioni vive delle persone della famiglia.
pub async fn requestable(
    locale: &str,
    family: &[Uuid],
) -> laravel::Result<Vec<RequestableEnrollment>> {
    // SQL: join con persona e offerta, nome dell'offerta dal jsonb i18n
    crate::sql::query(
        "select e.id as enrollment_id, e.person_id, p.first_name || ' ' || p.last_name as person_name,
                coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') as offer_name
         from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
         where e.person_id = any($2) and e.status = any($3)
         order by person_name, offer_name",
    )
    .bind(locale)
    .bind(family)
    .bind(crate::models::Enrollment::ATTENDING.to_vec())
    .all()
    .await
}

/// La persona di un'iscrizione e se l'iscrizione è in corso.
pub async fn enrollment_person(enrollment: Uuid) -> laravel::Result<Option<(Uuid, bool)>> {
    let attending = crate::models::Enrollment::ATTENDING;
    db::table("enrollment")
        .select(["person_id"])
        .add_select([db::raw!("status in ({...attending})").alias("live")])
        .filter(col("id").eq(enrollment))
        .first()
        .await
}

/// Le richieste di attestato delle persone della famiglia, dalla più recente.
pub async fn requests(locale: &str, family: &[Uuid]) -> laravel::Result<Vec<DocumentRequest>> {
    // SQL: join con persona, iscrizione e offerta, nome dell'offerta dal jsonb i18n
    crate::sql::query_built(&format!(
        "{ROWS} where r.person_id = any($2) order by r.created_at desc"
    ))
    .bind(locale)
    .bind(family)
    .all()
    .await
}
