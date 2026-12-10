//! Le lezioni e le presenze di una persona in un periodo, per la sezione Attività della scheda.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::register::{FamilyLesson, PeriodQuery, lessons_of};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::EnrollmentPolicy;
use crate::support::time::to_utc;

/// Le lezioni della persona nel periodo, con la presenza registrata (come le vede la famiglia:
/// mai la nota privata). Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/register", tag = "register",
    params(("person" = uuid::Uuid, Path), PeriodQuery), security(("session" = [])),
    responses((status = 200, body = Vec<FamilyLesson>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
    Query(q): Query<PeriodQuery>,
) -> laravel::Result<Json<Vec<FamilyLesson>>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    let lessons = lessons_of(
        &current.tenant.default_locale,
        person.id,
        to_utc(q.from),
        to_utc(q.to),
    )
    .await?;
    Ok(Json(lessons))
}
