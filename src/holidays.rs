//! Festività e chiusure dell'ente: un periodo con un nome. Le lezioni del calendario e delle
//! assegnazioni che ci cadono diventano «Festività» (lo stato `holiday` del tipo di offerta) finché
//! nessuno le registra in altro modo; togliendo la festività tornano da registrare.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::create;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, HolidayPolicy};
use crate::support::time::{from_naive, to_naive};

const HOLIDAY: &str = "holiday";

/// Segna «Festività» le lezioni da registrare che cadono in una festività (tutte, o di un'offerta).
/// Solo dove il tipo di offerta ha lo stato `holiday`; le lezioni fuori calendario no: sono volute.
pub(crate) async fn apply(offer: Option<Uuid>) -> Result<u64, AppError> {
    // SQL: update con join su offerta e tipo, data nel fuso e contenimento jsonb
    let done = crate::sql::query(
        "update occurrence o set state = $1, holiday_id = h.id
         from holiday h, offer f left join offer_type t on t.tenant_id = f.tenant_id and t.id = f.offer_type_id
         where f.tenant_id = o.tenant_id and f.id = o.offer_id and ($2::uuid is null or o.offer_id = $2)
           and o.state is null and o.recorded_at is null and o.active and o.origin <> 'extra'
           and (o.starts_at at time zone 'Europe/Rome')::date between h.starts_on and h.ends_on
           and (t.occurrence_states is null or t.occurrence_states @> jsonb_build_array(jsonb_build_object('code', $1::text)))",
    )
    .bind(HOLIDAY)
    .bind(offer).exec()
    .await?;
    Ok(done)
}

/// Pasqua (calendario gregoriano, algoritmo di Meeus/Jones/Butcher).
fn easter(year: i32) -> NaiveDate {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let (d, e) = (b / 4, b % 4);
    let g = (8 * b + 13) / 25;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 19 * l) / 433;
    let month = (h + l - 7 * m + 90) / 25;
    let day = (h + l - 7 * m + 33 * month + 19) % 32;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32).expect("data di Pasqua")
}

/// Le festività nazionali italiane di un anno.
pub(crate) fn national(year: i32) -> Vec<(NaiveDate, &'static str)> {
    let d = |m, g| NaiveDate::from_ymd_opt(year, m, g).expect("data fissa");
    let pasqua = easter(year);
    vec![
        (d(1, 1), "Capodanno"),
        (d(1, 6), "Epifania"),
        (pasqua, "Pasqua"),
        (
            pasqua.succ_opt().expect("giorno dopo"),
            "Lunedì dell'Angelo",
        ),
        (d(4, 25), "Festa della Liberazione"),
        (d(5, 1), "Festa del lavoro"),
        (d(6, 2), "Festa della Repubblica"),
        (d(8, 15), "Ferragosto"),
        (d(11, 1), "Ognissanti"),
        (d(12, 8), "Immacolata Concezione"),
        (d(12, 25), "Natale"),
        (d(12, 26), "Santo Stefano"),
    ]
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Holiday {
    pub id: Uuid,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    pub name: String,
    /// Lezioni che la festività ha segnato e nessuno ha cambiato.
    pub lessons: i64,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct YearQuery {
    pub year: i32,
}

/// Le festività che toccano un anno. Permesso `person.read`.
#[utoipa::path(get, path = "/holidays", tag = "register", params(YearQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Holiday>)))]
pub async fn list(
    current: CurrentAccount,
    Query(q): Query<YearQuery>,
) -> Result<Json<Vec<Holiday>>, AppError> {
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
    let lessons: Vec<(Uuid, i64)> = db::table("occurrence")
        .select(("holiday_id", col("*").count().alias("lessons")))
        .filter(col("holiday_id").is_in(&ids) & col("state").eq(HOLIDAY))
        .group_by(["holiday_id"])
        .get()
        .await?;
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct HolidayInput {
    pub starts_on: NaiveDate,
    /// Assente = un giorno solo.
    pub ends_on: Option<NaiveDate>,
    pub name: String,
}

/// Nuova festività o chiusura (es. vacanze di Natale): le lezioni già nel registro in quei giorni
/// diventano «Festività». Permesso `structure.manage`.
#[utoipa::path(post, path = "/holidays", tag = "register", request_body = HolidayInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody, description = "`occurrence.invalid`")))]
pub async fn create(
    current: CurrentAccount,
    Json(h): Json<HolidayInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    let ends_on = h.ends_on.unwrap_or(h.starts_on);
    let name = h.name.trim();
    if ends_on < h.starts_on || name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::OccurrenceInvalid(
            "periodo e nome della festività".into(),
        ));
    }
    current.authorize(HolidayPolicy::manage, ()).await?;
    let id = create!(models::Holiday {
        starts_on: from_naive(h.starts_on),
        ends_on: from_naive(ends_on),
        name,
    })
    .await?
    .id;
    apply(None).await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NationalInput {
    pub year: i32,
}

/// Aggiunge le festività nazionali di un anno, saltando i giorni che hanno già una festività.
/// Restituisce quante ne ha aggiunte. Permesso `structure.manage`.
#[utoipa::path(post, path = "/holidays/national", tag = "register", request_body = NationalInput,
    security(("session" = [])), responses((status = 200, body = i64)))]
pub async fn add_national(
    current: CurrentAccount,
    Json(n): Json<NationalInput>,
) -> Result<Json<i64>, AppError> {
    if !(2000..=2100).contains(&n.year) {
        return Err(AppError::OccurrenceInvalid("anno".into()));
    }
    current.authorize(HolidayPolicy::manage, ()).await?;
    let mut added = 0;
    for (day, name) in national(n.year) {
        // SQL: `insert … where not exists` in una sola istruzione (leggere e poi scrivere darebbe doppioni)
        let done = crate::sql::query(
            "insert into holiday (starts_on, ends_on, name) select $1, $1, $2
             where not exists (select 1 from holiday where $1 between starts_on and ends_on)",
        )
        .bind(day)
        .bind(name)
        .exec()
        .await?;
        added += done as i64;
    }
    apply(None).await?;
    Ok(Json(added))
}

/// Toglie una festività: le lezioni che aveva segnato e nessuno ha cambiato tornano da registrare.
/// Permesso `structure.manage`.
#[utoipa::path(delete, path = "/holidays/{holiday}", tag = "register", params(("holiday" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn remove(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.authorize(HolidayPolicy::manage, ()).await?;
    let holiday = models::Holiday::find(id).await?.ok_or(AppError::NotFound)?;
    db::table("occurrence")
        .filter(col("holiday_id").eq(id) & col("state").eq(HOLIDAY))
        .filter(col("recorded_at").is_null())
        .update(values! { state: None::<String>, holiday_id: None::<Uuid> })
        .await?;
    holiday.delete().await?;
    // un'altra festività negli stessi giorni le riprende
    apply(None).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    #[test]
    fn pasqua_e_festivita() {
        assert_eq!(easter(2026), NaiveDate::from_ymd_opt(2026, 4, 5).unwrap());
        assert_eq!(easter(2027), NaiveDate::from_ymd_opt(2027, 3, 28).unwrap());
        assert_eq!(easter(2025), NaiveDate::from_ymd_opt(2025, 4, 20).unwrap());
        let days = national(2027);
        assert_eq!(days.len(), 12);
        assert!(days.contains(&(
            NaiveDate::from_ymd_opt(2027, 3, 29).unwrap(),
            "Lunedì dell'Angelo"
        )));
        assert!(days.iter().all(|(d, _)| d.year() == 2027));
    }
}
