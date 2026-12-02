//! Carnet e abbonamenti (analisi M9, §18.1): un'offerta con la regola del titolo vende ingressi
//! (carnet) o un periodo senza limite (abbonamento) sugli spazi indicati. Il titolo nasce quando
//! l'iscrizione prende il posto; prenotare col titolo consuma un ingresso, annullare lo rende.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{OFFER_MANAGE, PAYMENT_RECORD, PERSON_READ, has};

/// Titolo da usare: titolare, ingressi, validità, spazi, stato dell'iscrizione.
type Title = (Uuid, Option<i32>, NaiveDate, NaiveDate, Vec<Uuid>, String);

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct PassRule {
    /// Ingressi del carnet; assente = abbonamento senza limite.
    pub units: Option<i32>,
    /// Giorni di validità dal giorno in cui nasce.
    pub valid_days: i32,
    /// Spazi su cui vale; vuoto = tutti i prenotabili.
    #[serde(default)]
    pub space_ids: Vec<Uuid>,
}

/// La regola del titolo d'ingresso dell'offerta, se ne vende uno. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{id}/pass-rule", tag = "bookings", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Option<PassRule>), (status = 404, body = ErrorBody)))]
pub async fn rule(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Option<PassRule>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rule: Option<Value> = sqlx::query_scalar("select pass_rule from offer where id = $1")
        .bind(offer)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(Json(rule.and_then(|r| serde_json::from_value(r).ok())))
}

/// Imposta o toglie (`null`) la regola del titolo dell'offerta. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{id}/pass-rule", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = Option<PassRule>, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn set_rule(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(rule): Json<Option<PassRule>>,
) -> Result<StatusCode, AppError> {
    if rule
        .as_ref()
        .is_some_and(|r| r.valid_days <= 0 || r.units.is_some_and(|u| u <= 0))
    {
        return Err(AppError::SpaceInvalid(
            "ingressi e giorni di validità".into(),
        ));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    let done = sqlx::query("update offer set pass_rule = $2 where id = $1")
        .bind(offer)
        .bind(rule.map(|r| serde_json::to_value(r).expect("json")))
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Il titolo dell'iscrizione che ha preso il posto, se l'offerta ne vende uno (una volta sola).
pub(crate) async fn issue(conn: &mut PgConnection, enrollment: Uuid) -> Result<(), AppError> {
    let found: Option<(Uuid, Option<Value>)> = sqlx::query_as(
        "select e.person_id, o.pass_rule from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.id = $1",
    )
    .bind(enrollment)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((person, Some(rule))) = found else {
        return Ok(());
    };
    let Ok(rule) = serde_json::from_value::<PassRule>(rule) else {
        return Ok(());
    };
    sqlx::query(
        "insert into pass (enrollment_id, person_id, units_total, valid_from, valid_to, space_ids)
         values ($1, $2, $3, current_date, current_date + $4, $5) on conflict do nothing",
    )
    .bind(enrollment)
    .bind(person)
    .bind(rule.units)
    .bind(rule.valid_days)
    .bind(&rule.space_ids)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Pass {
    pub id: Uuid,
    pub offer_name: String,
    /// Assente = abbonamento senza limite di ingressi.
    pub units_total: Option<i32>,
    pub used: i64,
    pub remaining: Option<i64>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub space_ids: Vec<Uuid>,
}

const PASSES: &str = "select t.id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name, t.units_total,
            coalesce((select sum(u.units) from pass_use u where u.pass_id = t.id), 0)::bigint as used,
            (t.units_total - coalesce((select sum(u.units) from pass_use u where u.pass_id = t.id), 0))::bigint as remaining,
            t.valid_from, t.valid_to, t.space_ids
     from pass t
     join enrollment e on e.tenant_id = t.tenant_id and e.id = t.enrollment_id
     join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id";

/// I titoli d'ingresso della persona: la segreteria di tutti, gli altri propri e dei figli.
#[utoipa::path(get, path = "/persons/{id}/passes", tag = "bookings", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Pass>), (status = 404, body = ErrorBody)))]
pub async fn of_person(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<Pass>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    if person != current.person_id && !has(&mut tx, current.id, PAYMENT_RECORD).await? {
        crate::portal::visible(&mut tx, current.person_id, person).await?;
    }
    let rows = sqlx::query_as(&format!(
        "{PASSES} where t.person_id = $1 and e.status in ('active', 'trial') order by t.valid_to desc"
    ))
    .bind(person)
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Consuma un ingresso del titolo per la prenotazione: della persona, valido quel giorno, sullo
/// spazio, con ingressi rimasti.
pub(crate) async fn spend(
    conn: &mut PgConnection,
    pass: Uuid,
    person: Uuid,
    space: Uuid,
    day: NaiveDate,
    booking: Uuid,
    units: i32,
) -> Result<(), AppError> {
    let invalid = |why: &str| AppError::SpaceInvalid(why.into());
    let row: Option<Title> = sqlx::query_as(
        "select t.person_id, t.units_total, t.valid_from, t.valid_to, t.space_ids, e.status
         from pass t join enrollment e on e.tenant_id = t.tenant_id and e.id = t.enrollment_id
         where t.id = $1 for update of t",
    )
    .bind(pass)
    .fetch_optional(&mut *conn)
    .await?;
    let (owner, units_total, from, to, spaces, status) =
        row.ok_or_else(|| invalid("titolo sconosciuto"))?;
    if owner != person || !["active", "trial"].contains(&status.as_str()) {
        return Err(invalid("il titolo è di un'altra persona o non è attivo"));
    }
    if day < from || day > to {
        return Err(invalid("il titolo non vale in quel giorno"));
    }
    if !spaces.is_empty() && !spaces.contains(&space) {
        return Err(invalid("il titolo non vale per questo spazio"));
    }
    if let Some(total) = units_total {
        let used: i64 = sqlx::query_scalar(
            "select coalesce(sum(units), 0)::bigint from pass_use where pass_id = $1",
        )
        .bind(pass)
        .fetch_one(&mut *conn)
        .await?;
        if used + i64::from(units) > i64::from(total) {
            return Err(invalid("ingressi del carnet finiti"));
        }
    }
    // un ingresso per turno
    sqlx::query("insert into pass_use (pass_id, booking_id, units) values ($1, $2, $3)")
        .bind(pass)
        .bind(booking)
        .bind(units as i16)
        .execute(conn)
        .await?;
    Ok(())
}
