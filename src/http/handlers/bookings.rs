//! Prenotazioni degli spazi dal portale e dalla segreteria: prenotare, elencare, correggere,
//! annullare, confermare, rifiutare e cambiare stato. La logica è in `actions::bookings` e
//! `booking_flow`.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::HeaderMap;
use chrono::{Duration, Utc};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};

use crate::AppState;
use crate::actions::bookings::{
    Booking, BookingInput, Space, bookings_sql, clean_tags, invalid, rules_of, space_of,
};
use crate::actions::conditions;
use crate::auth::CurrentAccount;
use crate::booking_flow::Via;
use crate::error::{AppError, ErrorBody};
use crate::forms::{Answers, Attendee};
use crate::models::{Booking as BookingRow, BookingPolicy};
use crate::permissions::{PAYMENT_RECORD, has};
use crate::support::time::to_utc;
use uuid::Uuid;

/// Dal portale prenota chi lo spazio ammette: i soci dell'ente se è per i soci, e chi soddisfa
/// la condizione.
async fn admitted(space: Uuid, s: &Space, person: Uuid) -> Result<(), AppError> {
    if s.access == "members" && !crate::space_rates::is_member(space, person).await? {
        return Err(AppError::SpaceNotAllowed("solo soci".into()));
    }
    if let Some(cond) = &s.condition {
        let today = crate::tenancy::today().await?;
        let facts = conditions::person_facts(person, today).await?;
        if !conditions::evaluate(cond, &facts) {
            return Err(AppError::SpaceNotAllowed("condizione dello spazio".into()));
        }
    }
    Ok(())
}

/// Chi prenota per chi: la segreteria (`payment.record`) per chiunque, gli altri per sé e per i
/// minori di cui sono tutori.
pub(crate) async fn may_book(current: &CurrentAccount, person: Uuid) -> Result<(), AppError> {
    if person == current.person_id || has(current.id, PAYMENT_RECORD).await? {
        return Ok(());
    }
    crate::actions::portal::visible(current.person_id, person)
        .await
        .map(|_| ())
}

/// Prenota un orario: libero, nelle fasce di apertura, entro l'anticipo e con le persone
/// ammesse. Resta trattenuto per pagare (gratis = confermato subito). Basta l'accesso.
#[utoipa::path(post, path = "/bookings", tag = "bookings", request_body = BookingInput, security(("session" = [])),
    responses((status = 201, body = Booking), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: qualcuno l'ha preso prima")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(b): Valid<BookingInput>,
) -> laravel::Result<Created<Booking>> {
    may_book(&current, b.person_id).await?;
    let locale = &current.tenant.default_locale;
    let sp = space_of(b.space_id, locale).await?;
    let office = has(current.id, PAYMENT_RECORD).await?;
    if !office {
        admitted(b.space_id, &sp, b.person_id).await?;
    }
    let family: Vec<Uuid> = crate::actions::portal::family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let others =
        crate::booking_shares::resolve(sp.entity, b.person_id, office, &family, &b.participants)
            .await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let via = Via {
        account: Some(current.id),
        office,
        origin: &origin,
    };
    let booking = crate::booking_flow::create(&sp, &b, &others, &via).await?;
    // SQL: la query delle prenotazioni (addebiti, quote e partecipanti in jsonb, text[])
    let made = crate::sql::query_built(&format!("{} where b.id = $2", bookings_sql()))
        .bind(locale)
        .bind(booking)
        .one()
        .await?;
    Ok(Created(made))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CancelInput {
    pub reason: String,
}

/// Annulla una prenotazione: chi l'ha fatta fino alle ore della regola prima dell'inizio, la
/// segreteria sempre.
#[utoipa::path(post, path = "/bookings/{booking}/cancel", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = CancelInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn cancel(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(c): Valid<CancelInput>,
) -> laravel::Result<NoContent> {
    let b = crate::booking_flow::locked(booking).await?;
    let (space, person, starts_at) = (b.space_id, b.person_id, to_utc(b.starts_at));
    may_book(&current, person).await?;
    if !has(current.id, PAYMENT_RECORD).await? {
        let rules = rules_of(space).await?;
        if starts_at - Duration::hours(rules.cancel_hours) < Utc::now() {
            return Err(invalid(format!(
                "si annulla fino a {} ore prima",
                rules.cancel_hours
            ))
            .into());
        }
    }
    let reason = Some(c.reason.trim())
        .filter(|r| !r.is_empty())
        .unwrap_or("Annullata");
    crate::booking_flow::close(booking, reason, "cancelled").await?;
    Ok(NoContent)
}

/// La segreteria conferma una prenotazione in attesa, o dà il posto a chi è in lista d'attesa
/// (se l'orario è libero: resta da pagare). Permesso `payment.record`.
#[utoipa::path(post, path = "/bookings/{booking}/confirm", tag = "bookings", params(("booking" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: l'orario non è libero")))]
pub async fn confirm(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let status = BookingRow::find(booking)
        .await?
        .ok_or(AppError::NotFound)?
        .status;
    if status == "waitlist" {
        crate::booking_flow::promote(booking, true, Some(current.id)).await?;
    } else {
        crate::booking_flow::approve(booking).await?;
    }
    Ok(NoContent)
}

/// La segreteria rifiuta una prenotazione: libera lo spazio e annulla l'addebito, chi ha
/// prenotato riceve il motivo. Permesso `payment.record`.
#[utoipa::path(post, path = "/bookings/{booking}/reject", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = CancelInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn reject(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(c): Valid<CancelInput>,
) -> laravel::Result<NoContent> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let reason = Some(c.reason.trim())
        .filter(|r| !r.is_empty())
        .unwrap_or("Rifiutata");
    crate::booking_flow::close(booking, reason, "rejected").await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BookingChange {
    /// Nuovo inizio, con `slots` turni di fila; assente lascia l'orario com'è.
    #[schema(value_type = Option<DateTime<Utc>>)]
    pub starts_at: Option<laravel::time::Timestamp>,
    pub slots: Option<i32>,
    pub party_size: i32,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub answers: Answers,
    #[serde(default)]
    pub attendees: Vec<Attendee>,
    /// I tag della prenotazione; assente = restano quelli che ha.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

/// La segreteria corregge orario, persone e dati di una prenotazione aperta; il prezzo non
/// cambia. Permesso `payment.record`.
#[utoipa::path(put, path = "/bookings/{booking}", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = BookingChange, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: il nuovo orario è preso")))]
pub async fn update(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(c): Valid<BookingChange>,
) -> laravel::Result<NoContent> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let change = crate::booking_flow::Change {
        starts_at: c.starts_at.map(to_utc),
        slots: c.slots,
        party_size: c.party_size,
        answers: &c.answers,
        attendees: &c.attendees,
    };
    crate::booking_flow::change(booking, &change).await?;
    if let Some(tags) = &c.tags {
        // SQL: `tags` è un jsonb, che il query builder non lega
        crate::sql::query("update booking set tags = $2 where id = $1")
            .bind(booking)
            .bind(serde_json::json!(clean_tags(tags)))
            .exec()
            .await?;
    }
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct StatusInput {
    /// `confirmed`, `pending`, `no_show`, `cancelled` o `rejected`.
    pub status: String,
    /// Il motivo, per chi annulla o rifiuta.
    #[serde(default)]
    pub reason: String,
}

/// La segreteria cambia lo stato di una prenotazione. Permesso `payment.record`.
#[utoipa::path(post, path = "/bookings/{booking}/status", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = StatusInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: l'orario non è libero")))]
pub async fn change_status(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(s): Valid<StatusInput>,
) -> laravel::Result<NoContent> {
    current.authorize(BookingPolicy::manage, ()).await?;
    crate::booking_flow::set_status(booking, &s.status, &s.reason, current.id).await?;
    Ok(NoContent)
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
    #[param(nullable)]
    pub space_id: Option<Uuid>,
    /// Solo di questa persona (e la segreteria vede tutti).
    #[param(nullable)]
    pub person_id: Option<Uuid>,
    /// Anche le annullate e le rifiutate.
    #[serde(default)]
    pub closed: bool,
    /// Solo degli spazi di questa tipologia.
    #[param(nullable)]
    pub kind: Option<String>,
    /// Solo con questo tag, della prenotazione o dello spazio.
    #[param(nullable)]
    pub tag: Option<String>,
}

/// Una prenotazione: la segreteria tutte, gli altri le proprie e dei figli (le altre sono 404).
#[utoipa::path(get, path = "/bookings/{booking}", tag = "bookings", params(("booking" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Booking), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
) -> laravel::Result<Json<Booking>> {
    // SQL: la query delle prenotazioni (addebiti, quote e partecipanti in jsonb, text[])
    let row: Booking = crate::sql::query_built(&format!("{} where b.id = $2", bookings_sql()))
        .bind(&current.tenant.default_locale)
        .bind(booking)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    may_book(&current, row.person_id).await?;
    Ok(Json(row))
}

/// Prenotazioni di un periodo: la segreteria tutte, gli altri le proprie e dei figli.
#[utoipa::path(get, path = "/bookings", tag = "bookings", params(ListQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Booking>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
) -> laravel::Result<Json<Vec<Booking>>> {
    let office = has(current.id, PAYMENT_RECORD).await?;
    if !office {
        let person = q.person_id.ok_or(AppError::Forbidden(PAYMENT_RECORD))?;
        may_book(&current, person).await?;
    }
    // SQL: la query delle prenotazioni, coi tag (jsonb) di prenotazione e spazio
    let rows = crate::sql::query_built(&format!(
        "{} where b.starts_at < $3 and b.ends_at > $2 and ($4::uuid is null or b.space_id = $4)
                      and ($5::uuid is null or b.person_id = $5) and ($6 or b.status not in ('cancelled', 'rejected'))
                      and ($7::text is null or s.kind = $7)
                      and ($8::text is null or b.tags @> jsonb_build_array($8::text) or s.tags @> jsonb_build_array($8::text))
         order by b.starts_at",
        bookings_sql()
    ))
    .bind(&current.tenant.default_locale)
    .bind(to_utc(q.from))
    .bind(to_utc(q.to))
    .bind(q.space_id)
    .bind(q.person_id)
    .bind(q.closed)
    .bind(&q.kind)
    .bind(q.tag.as_deref().map(|t| t.trim().to_lowercase())).all()
    .await?;
    Ok(Json(rows))
}
