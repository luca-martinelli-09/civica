//! Le lezioni di tutta la famiglia, dal portale.

use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::portal::family;
use crate::actions::register::{FamilyLesson, PeriodQuery, lessons_of};
use crate::auth::CurrentAccount;
use crate::http::Query;
use crate::support::time::to_utc;

#[derive(Serialize, utoipa::ToSchema)]
pub struct FamilyPersonLessons {
    pub person_id: Uuid,
    pub lessons: Vec<FamilyLesson>,
}

/// Le lezioni di un periodo di tutta la famiglia, in una risposta. Basta l'accesso.
#[utoipa::path(get, path = "/portal/lessons", tag = "portal", params(PeriodQuery), security(("session" = [])),
    responses((status = 200, body = Vec<FamilyPersonLessons>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<PeriodQuery>,
) -> laravel::Result<Json<Vec<FamilyPersonLessons>>> {
    let locale = &current.tenant.default_locale;
    let mut people = vec![];
    for p in family(current.person_id).await? {
        people.push(FamilyPersonLessons {
            person_id: p.id,
            lessons: lessons_of(locale, p.id, to_utc(q.from), to_utc(q.to)).await?,
        });
    }
    Ok(Json(people))
}
