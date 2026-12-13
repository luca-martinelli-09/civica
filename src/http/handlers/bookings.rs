//! Prenotazioni degli spazi dal portale e dalla segreteria: prenotare, elencare, correggere,
//! annullare, confermare, rifiutare e cambiare stato. La logica è in `actions::bookings` e
//! `booking_flow`.

use crate::http::Query;
use crate::http::Valid;
use axum::http::HeaderMap;
use chrono::Duration;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};

use crate::AppState;
use crate::actions::booking_lists::{self, BookingPage, ListQuery, PagedQuery};
use crate::actions::bookings::{Booking, BookingInput, Space, invalid, rules_of, space_of};
use crate::actions::conditions;
use crate::auth::CurrentAccount;
use crate::booking_flow::Via;
use crate::error::{AppError, ErrorBody};
use crate::forms::{Answers, Attendee};
use crate::models::{Booking as BookingRow, BookingPolicy};
use crate::pagination::PageQuery;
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
/// ammesse. Resta trattenuto per pagare (gratis = confermato subito). Dal portale, per un minore
/// della famiglia, chi prenota firma come tutore e dà i consensi obbligatori che mancano (vedi
/// `actions::booking_guardians`). Basta l'accesso.
#[utoipa::path(post, path = "/bookings", tag = "bookings", request_body = BookingInput, security(("session" = [])),
    responses((status = 201, body = Booking), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`); per un minore `booking.guardian_required`, `booking.declaration_required`, `booking.consent_required` (con `detail`)"),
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
    // per i minori della propria famiglia: firma di chi prenota e consensi obbligatori; vale anche
    // per chi ha la segreteria e prenota per i suoi figli, non per la prenotazione allo sportello...
    let signing = if office && !family.contains(&b.person_id) {
        None
    } else {
        let people: Vec<Uuid> = std::iter::once(b.person_id)
            .chain(others.iter().copied().filter(|p| family.contains(p)))
            .collect();
        let rule = rules_of(b.space_id).await?.guardian_signature_rule;
        Some(
            crate::actions::booking_guardians::check(
                current.person_id,
                sp.entity,
                locale,
                &rule,
                &people,
                b.declaration,
                &b.consents,
            )
            .await?,
        )
    };
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let via = Via {
        account: Some(current.id),
        office,
        origin: &origin,
        awaiting_signature: signing.as_ref().is_some_and(|s| !s.complete),
    };
    let booking = crate::booking_flow::create(&sp, &b, &others, &via).await?;
    if let Some(signing) = &signing {
        crate::actions::booking_guardians::record(
            booking,
            current.person_id,
            current.id,
            signing,
            b.declaration,
            &b.consents,
        )
        .await?;
    }
    let made = booking_lists::find(locale, booking)
        .await?
        .ok_or(AppError::NotFound)?;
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
        if starts_at - Duration::hours(rules.cancel_hours) < crate::support::time::now_utc() {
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
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`); `booking.signatures_missing`: un minore ha la firma di un solo tutore e lo spazio li vuole entrambi"),
              (status = 409, body = ErrorBody, description = "`space.busy`: l'orario non è libero")))]
pub async fn confirm(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let row = BookingRow::find(booking).await?.ok_or(AppError::NotFound)?;
    if row.status == "waitlist" {
        crate::booking_flow::promote(booking, true, Some(current.id)).await?;
    } else {
        crate::actions::booking_guardians::ensure_signed(&row, &current.tenant.default_locale)
            .await?;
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
        booking_lists::set_tags(booking, tags).await?;
    }
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct StatusInput {
    /// `confirmed`, `pending`, `no_show`, `waitlist`, `cancelled` o `rejected`, da qualunque stato.
    pub status: String,
    /// Il motivo, per chi annulla o rifiuta.
    #[serde(default)]
    pub reason: String,
    /// Riaprendo una prenotazione si va oltre la capienza (dopo `booking.over_capacity`).
    #[serde(default)]
    pub allow_over_capacity: bool,
}

/// La segreteria cambia lo stato di una prenotazione, anche riaprendo un'annullata. Permesso
/// `payment.record`.
#[utoipa::path(post, path = "/bookings/{booking}/status", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = StatusInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: l'orario non è libero; `booking.over_capacity`: i posti sono finiti, si rimanda con `allow_over_capacity`")))]
pub async fn change_status(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(s): Valid<StatusInput>,
) -> laravel::Result<NoContent> {
    current.authorize(BookingPolicy::manage, ()).await?;
    crate::booking_flow::set_status(
        booking,
        &s.status,
        &s.reason,
        current.id,
        s.allow_over_capacity,
    )
    .await?;
    Ok(NoContent)
}

/// Una prenotazione: la segreteria tutte, gli altri le proprie e dei figli (le altre sono 404).
#[utoipa::path(get, path = "/bookings/{booking}", tag = "bookings", params(("booking" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Booking), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
) -> laravel::Result<Json<Booking>> {
    let row = booking_lists::find(&current.tenant.default_locale, booking)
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
    let rows = booking_lists::between(&current.tenant.default_locale, &q).await?;
    Ok(Json(rows))
}

/// Le prenotazioni di un periodo a pagine, coi filtri e l'ordine delle colonne, per la pagina
/// della segreteria. Permesso `payment.record`.
#[utoipa::path(get, path = "/bookings/paged", tag = "bookings", params(PagedQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = BookingPage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge")))]
pub async fn paged(
    current: CurrentAccount,
    Query(q): Query<PagedQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<BookingPage>> {
    current.authorize(BookingPolicy::manage, ()).await?;
    Ok(Json(
        booking_lists::page(&current.tenant.default_locale, &q, &page).await?,
    ))
}
