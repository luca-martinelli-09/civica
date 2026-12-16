//! Festività e chiusure dell'ente: un periodo con un nome. Le lezioni che ci cadono diventano
//! «Festività» finché nessuno le registra in altro modo; togliendo la festività tornano da registrare.

use crate::http::Query;
use crate::http::Valid;
use chrono::NaiveDate;
use laravel::db;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::holidays::apply;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, HolidayPolicy};
use crate::support::time::to_naive;

#[derive(Serialize, utoipa::ToSchema)]
pub struct Holiday {
    pub id: Uuid,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    pub name: String,
    /// Lezioni che la festività ha segnato e nessuno ha cambiato.
    pub lessons: i64,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct YearQuery {
    pub year: i32,
}

/// Le festività che toccano un anno. Permesso `person.read`.
#[utoipa::path(get, path = "/holidays", tag = "register", params(YearQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Holiday>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<YearQuery>,
) -> laravel::Result<Json<Vec<Holiday>>> {
    current.authorize(HolidayPolicy::view_any, ()).await?;
    let year = q.year;
    let holidays = models::Holiday::query()
        .filter(db::raw!(
            "extract(year from starts_on) <= {year} and extract(year from ends_on) >= {year}"
        ))
        .order_by(models::Holiday::starts_on)
        .order_by(models::Holiday::name)
        .get()
        .await?;
    let ids: Vec<Uuid> = holidays.iter().map(|h| h.id).collect();
    let lessons = crate::actions::data::holidays::lessons(&ids).await?;
    let rows = holidays
        .into_iter()
        .map(|h| Holiday {
            lessons: lessons
                .iter()
                .find(|(id, _)| *id == h.id)
                .map_or(0, |l| l.1),
            id: h.id,
            starts_on: to_naive(h.starts_on),
            ends_on: to_naive(h.ends_on),
            name: h.name,
        })
        .collect();
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct HolidayInput {
    #[schema(value_type = NaiveDate)]
    pub starts_on: laravel::time::civil::Date,
    /// Assente = un giorno solo.
    #[schema(value_type = Option<NaiveDate>)]
    pub ends_on: Option<laravel::time::civil::Date>,
    pub name: String,
}

/// L'ultimo giorno e il nome, controllati.
fn check(h: &HolidayInput) -> Result<(laravel::time::civil::Date, &str), AppError> {
    let ends_on = h.ends_on.unwrap_or(h.starts_on);
    let name = h.name.trim();
    if ends_on < h.starts_on || name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::OccurrenceInvalid(
            "periodo e nome della festività".into(),
        ));
    }
    Ok((ends_on, name))
}

/// Nuova festività o chiusura (es. vacanze di Natale): le lezioni già nel registro in quei giorni
/// diventano «Festività». Permesso `structure.manage`.
#[utoipa::path(post, path = "/holidays", tag = "register", request_body = HolidayInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`occurrence.invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(h): Valid<HolidayInput>,
) -> laravel::Result<Created<Saved>> {
    let (ends_on, name) = check(&h)?;
    current.authorize(HolidayPolicy::manage, ()).await?;
    let id = create!(models::Holiday {
        starts_on: h.starts_on,
        ends_on,
        name,
    })
    .await?
    .id;
    apply(None).await?;
    Ok(Created(Saved { id }))
}

/// Modifica una festività: le lezioni che aveva segnato e nessuno ha cambiato tornano da registrare,
/// quelle nei giorni nuovi diventano «Festività». Permesso `structure.manage`.
#[utoipa::path(put, path = "/holidays/{holiday}", tag = "register", params(("holiday" = Uuid, Path)),
    request_body = HolidayInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid`"), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    mut holiday: models::Holiday,
    Valid(h): Valid<HolidayInput>,
) -> laravel::Result<NoContent> {
    let (ends_on, name) = check(&h)?;
    current.authorize(HolidayPolicy::manage, ()).await?;
    crate::actions::data::holidays::release(holiday.id).await?;
    save!(holiday {
        starts_on: h.starts_on,
        ends_on,
        name,
    })
    .await?;
    apply(None).await?;
    Ok(NoContent)
}

/// Toglie una festività: le lezioni che aveva segnato e nessuno ha cambiato tornano da registrare.
/// Permesso `structure.manage`.
#[utoipa::path(delete, path = "/holidays/{holiday}", tag = "register", params(("holiday" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    holiday: models::Holiday,
) -> laravel::Result<NoContent> {
    current.authorize(HolidayPolicy::manage, ()).await?;
    let id = holiday.id;
    crate::actions::data::holidays::release(id).await?;
    holiday.delete().await?;
    // un'altra festività negli stessi giorni le riprende
    apply(None).await?;
    Ok(NoContent)
}
