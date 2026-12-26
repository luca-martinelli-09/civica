//! La famiglia segna la presenza alla lezione di cui ha inquadrato il QR.

use chrono::{DateTime, Utc};
use laravel::http::{Json, NoContent};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::lesson_checkins::{check_in, lesson};
use crate::actions::register::{enrollment_in, roster};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::{Query, Valid};
use crate::support::time::to_utc;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CheckinQuery {
    /// Il codice del QR.
    pub code: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CheckinInput {
    /// Il codice del QR.
    pub code: String,
    pub person_ids: Vec<Uuid>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CheckinPerson {
    pub person_id: Uuid,
    pub name: String,
    /// Ha già una presenza (o un'assenza) registrata.
    pub recorded: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct LessonCheckin {
    pub offer_name: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// Chi della famiglia è nell'elenco della lezione.
    pub people: Vec<CheckinPerson>,
}

/// La lezione del QR e chi della famiglia può segnarsi. Basta l'accesso.
#[utoipa::path(get, path = "/portal/lesson-checkin", tag = "portal", params(CheckinQuery), security(("session" = [])),
    responses((status = 200, body = LessonCheckin),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid`: codice scaduto o lezione non in corso"),
              (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Query(q): Query<CheckinQuery>,
) -> laravel::Result<Json<LessonCheckin>> {
    let o = lesson(current.tenant.id, &q.code).await?;
    let roster = roster(o.id).await?;
    let mut people = vec![];
    for p in crate::actions::portal::family(current.person_id).await? {
        if enrollment_in(o.id, p.id).await?.is_some() {
            people.push(CheckinPerson {
                person_id: p.id,
                name: format!("{} {}", p.first_name, p.last_name),
                recorded: roster
                    .iter()
                    .any(|r| r.person_id == p.id && r.status.is_some()),
            });
        }
    }
    let offer_name = crate::actions::data::occurrences::find(&current.tenant.default_locale, o.id)
        .await?
        .offer_name;
    Ok(Json(LessonCheckin {
        offer_name,
        starts_at: to_utc(o.starts_at),
        ends_at: to_utc(o.ends_at),
        people,
    }))
}

/// Segna presenti sé o i propri figli alla lezione del QR. Basta l'accesso.
#[utoipa::path(post, path = "/portal/lesson-checkin", tag = "portal", request_body = CheckinInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<CheckinInput>,
) -> laravel::Result<NoContent> {
    let o = lesson(current.tenant.id, &c.code).await?;
    if c.person_ids.is_empty() {
        return Err(AppError::OccurrenceInvalid("nessuna persona scelta".into()).into());
    }
    if c.person_ids.len() > 20 {
        return Err(AppError::OccurrenceInvalid("troppe persone insieme".into()).into());
    }
    for person in &c.person_ids {
        crate::actions::portal::visible(current.person_id, *person).await?;
        check_in(&o, *person).await?;
    }
    Ok(NoContent)
}
