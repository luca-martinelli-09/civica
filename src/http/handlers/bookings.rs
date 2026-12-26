//! Prenotazioni degli spazi dal portale e dalla segreteria: prenotare, elencare e correggere.
//! Annullare, confermare, rifiutare e cambiare stato sono sotto-risorse (`booking_*`). La logica
//! è in `actions::bookings` e `booking_flow`.

use crate::http::Query;
use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};

use crate::AppState;
use crate::actions::booking_lists::{self, ListQuery};
use crate::actions::bookings::{Booking, BookingInput, Space, rules_of, space_of};
use crate::actions::conditions;
use crate::auth::CurrentAccount;
use crate::booking_flow::Via;
use crate::error::{AppError, ErrorBody};
use crate::forms::{Answers, Attendee};
use crate::models::BookingPolicy;
use crate::permissions::PAYMENT_RECORD;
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

/// Chi lavora allo sportello delle prenotazioni: un ruolo su tutto l'ente, perché orari e spazi non
/// sono di una persona e un ruolo limitato vedrebbe quelle di tutti.
pub(crate) async fn office(current: &CurrentAccount) -> laravel::Result<bool> {
    crate::permissions::everywhere(current.id, PAYMENT_RECORD).await
}

/// Chi prenota per chi: la segreteria (`payment.record`) per chiunque, gli altri per sé e per i
/// minori di cui sono tutori.
pub(crate) async fn may_book(current: &CurrentAccount, person: Uuid) -> Result<(), AppError> {
    if person == current.person_id || office(current).await? {
        return Ok(());
    }
    crate::actions::portal::editable(current.person_id, person)
        .await
        .map(|_| ())
}

/// Chi vede le prenotazioni di chi: come `may_book`, ma a un tutore basta "può vedere".
async fn may_see(current: &CurrentAccount, person: Uuid) -> Result<(), AppError> {
    if person == current.person_id || office(current).await? {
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
    let office = office(&current).await?;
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
        family: &family,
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BookingChange {
    /// Nuovo inizio, con `slots` turni di fila; assente lascia l'orario com'è.
    #[schema(value_type = Option<DateTime<Utc>>)]
    pub starts_at: Option<laravel::time::Timestamp>,
    pub slots: Option<i32>,
    /// Spostata in un altro spazio, dall'orario `starts_at` (o da quello di adesso).
    #[serde(default)]
    pub space_id: Option<Uuid>,
    pub party_size: i32,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub answers: Answers,
    #[serde(default)]
    pub attendees: Vec<Attendee>,
    /// I tag della prenotazione; assente = restano quelli che ha.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    /// Spostata, lo si scrive per email a chi ha prenotato; assente = sì.
    #[serde(default)]
    pub notify: Option<bool>,
    /// Il nuovo prezzo, le quote o gli ingressi sono confermati (dopo `booking.price_change`).
    #[serde(default)]
    pub confirm_price: bool,
}

/// La segreteria corregge orario, spazio, persone e dati di una prenotazione aperta; spostarla si
/// può solo prima che inizi. Il prezzo (o gli ingressi del carnet) cambia solo con un altro spazio
/// o altri turni, e confermandolo. Permesso `payment.record`.
#[utoipa::path(put, path = "/bookings/{booking}", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = BookingChange, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: il nuovo orario è preso; `booking.price_change`: cambiano il prezzo, le quote divise o gli ingressi del carnet, con `detail` in JSON: `before` e `after` in centesimi, `shares` le quote (`name`, `before`, `after`, `paid`) se divisa, `pass` (`name`, `counted`, `before`, `after`) se cambiano gli ingressi; si rimanda con `confirm_price`; `booking.pass_invalid` (con `detail`): il carnet o l'abbonamento non vale dove o quando arriva, o non ha più ingressi; `charge.documented`, `charge.paid_beyond`: l'addebito non si cambia")))]
pub async fn update(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(c): Valid<BookingChange>,
) -> laravel::Result<NoContent> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let change = crate::booking_flow::Change {
        starts_at: c.starts_at.map(to_utc),
        slots: c.slots,
        space_id: c.space_id,
        party_size: c.party_size,
        answers: &c.answers,
        attendees: &c.attendees,
        notify: c.notify.unwrap_or(true),
        confirm_price: c.confirm_price,
        account: Some(current.id),
    };
    crate::booking_flow::change(booking, &change).await?;
    if let Some(tags) = &c.tags {
        booking_lists::set_tags(booking, tags).await?;
    }
    Ok(NoContent)
}

/// Una prenotazione: la segreteria tutte, gli altri le proprie e dei figli (le altre sono 404).
#[utoipa::path(get, path = "/bookings/{booking}", tag = "bookings", params(("booking" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Booking), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
) -> laravel::Result<Json<Booking>> {
    let mut row = booking_lists::find(&current.tenant.default_locale, booking)
        .await?
        .ok_or(AppError::NotFound)?;
    may_see(&current, row.person_id).await?;
    if !office(&current).await? {
        row.tags.clear();
    }
    Ok(Json(row))
}

/// Prenotazioni di un periodo: la segreteria tutte, gli altri le proprie e dei figli.
#[utoipa::path(get, path = "/bookings", tag = "bookings", params(ListQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Booking>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
) -> laravel::Result<Json<Vec<Booking>>> {
    let office = office(&current).await?;
    if !office {
        let person = q.person_id.ok_or(AppError::Forbidden(PAYMENT_RECORD))?;
        may_see(&current, person).await?;
    }
    let mut rows = booking_lists::between(&current.tenant.default_locale, &q, None).await?;
    if !office {
        rows.iter_mut().for_each(|b| b.tags.clear());
    }
    Ok(Json(rows))
}
