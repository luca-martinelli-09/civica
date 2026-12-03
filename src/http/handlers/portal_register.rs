//! Il registro di una persona della famiglia: lezioni, presenze, argomenti e compiti.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// Il registro di una persona della famiglia: lezioni, presenze, argomenti e compiti.
#[utoipa::path(get, path = "/portal/people/{person}/register", tag = "portal",
    params(("person" = Uuid, Path), crate::actions::register::PeriodQuery), security(("session" = [])),
    responses((status = 200, body = Vec<crate::actions::register::FamilyLesson>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Query(q): Query<crate::actions::register::PeriodQuery>,
) -> laravel::Result<Json<Vec<crate::actions::register::FamilyLesson>>> {
    visible(current.person_id, id).await?;
    let lessons = crate::actions::register::lessons_of(
        &current.tenant.default_locale,
        id,
        crate::support::time::to_utc(q.from),
        crate::support::time::to_utc(q.to),
    )
    .await?;
    Ok(Json(lessons))
}
