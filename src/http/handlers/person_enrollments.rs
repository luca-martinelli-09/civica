//! Le iscrizioni di una persona, per la sezione Attività della scheda.

use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::EnrollmentPolicy;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonEnrollment {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub status: String,
    pub participant_category: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
}

/// Le iscrizioni della persona alle offerte, prima quelle in corso, poi le più recenti.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/enrollments", tag = "offers", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<PersonEnrollment>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<PersonEnrollment>>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    // SQL: nome dell'offerta tradotto dal jsonb, join sull'offerta
    let rows = crate::sql::query(
        "select e.id, e.offer_id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name,
                e.status, e.participant_category, e.created_at
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.person_id = $1
         order by e.status in ('withdrawn', 'rejected', 'transferred'), e.created_at desc",
    )
    .bind(person.id)
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(rows))
}
