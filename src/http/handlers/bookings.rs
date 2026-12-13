//! Prenotazioni degli spazi dal portale e dalla segreteria: prenotare, elencare, correggere,
//! annullare, confermare, rifiutare e cambiare stato. La logica è in `actions::bookings` e
//! `booking_flow`.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::HeaderMap;
use chrono::Duration;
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
    /// Il nuovo prezzo è confermato (dopo `booking.price_change`).
    #[serde(default)]
    pub confirm_price: bool,
}

/// La segreteria corregge orario, spazio, persone e dati di una prenotazione aperta; spostarla si
/// può solo prima che inizi. Il prezzo cambia solo con un altro spazio o altri turni, e
/// confermandolo. Permesso `payment.record`.
#[utoipa::path(put, path = "/bookings/{booking}", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = BookingChange, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: il nuovo orario è preso; `booking.price_change`: il prezzo cambia, con `detail` il vecchio e il nuovo in centesimi (`2000 2500`), si rimanda con `confirm_price`; `charge.documented`, `charge.paid_beyond`: l'addebito non si cambia")))]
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

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PagedQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
    #[param(nullable)]
    pub space_id: Option<Uuid>,
    /// Solo degli spazi di questa tipologia.
    #[param(nullable)]
    pub kind: Option<String>,
    /// Solo con questo tag, della prenotazione o dello spazio.
    #[param(nullable)]
    pub tag: Option<String>,
    /// `active` (predefinito), `closed` (annullate e rifiutate) o `all`.
    #[param(nullable)]
    pub status: Option<String>,
    /// Tutte le quote pagate (o no).
    #[param(nullable)]
    pub paid: Option<bool>,
    /// Entrate col codice (o no).
    #[param(nullable)]
    pub checked_in: Option<bool>,
    /// Cerca in persona e spazio (ogni parola).
    #[param(nullable)]
    pub q: Option<String>,
    /// `when` (predefinito), `space`, `person`, `status`; `-` davanti per l'inverso.
    #[param(nullable)]
    pub sort: Option<String>,
}

/// Una pagina delle prenotazioni del periodo, con le scelte dei filtri.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct BookingPage {
    pub items: Vec<Booking>,
    /// Prenotazioni in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Le tipologie degli spazi prenotati nel periodo.
    pub kinds: Vec<String>,
    /// I tag di prenotazioni e spazi del periodo.
    pub tags: Vec<String>,
}

/// L'ordine da `?sort=`, sempre chiuso dall'`id`; uno che non c'è è `None`.
fn ordering(sort: Option<&str>) -> Option<&'static str> {
    Some(match sort.unwrap_or_default() {
        "" | "when" => "x.starts_at, x.id",
        "-when" => "x.starts_at desc, x.id",
        "space" => "lower(x.space_name), x.starts_at, x.id",
        "-space" => "lower(x.space_name) desc, x.starts_at, x.id",
        "person" => "lower(x.person_name), x.starts_at, x.id",
        "-person" => "lower(x.person_name) desc, x.starts_at, x.id",
        "status" => "x.status, x.starts_at, x.id",
        "-status" => "x.status desc, x.starts_at, x.id",
        _ => return None,
    })
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: Booking,
    total: i64,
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
    crate::actions::ledger::one_of(q.status.as_deref(), &["active", "closed", "all"])?;
    let order = ordering(q.sort.as_deref()).ok_or_else(|| {
        laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
    })?;
    let status = q
        .status
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("active");
    let tag = q
        .tag
        .as_deref()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty());
    let (from, to) = (to_utc(q.from), to_utc(q.to));
    // SQL: la query delle prenotazioni del periodo, filtri sulle sue colonne, conteggio a finestra
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "select x.*, count(*) over () as total from (
           {} where b.starts_at < $3 and b.ends_at > $2) x
         where ($4::uuid is null or x.space_id = $4)
           and ($5::text is null or x.space_kind = $5)
           and ($6::text is null or x.tags @> jsonb_build_array($6::text) or x.space_tags @> jsonb_build_array($6::text))
           and ($7 = 'all' or ($7 = 'closed') = (x.status in ('cancelled', 'rejected')))
           and ($8::bool is null or x.paid = $8)
           and ($9::bool is null or $9 = (x.checked_in_at is not null))
           and concat_ws(' ', x.person_name, x.space_name) ilike all($10::text[])
         order by {order}
         limit $11 offset $12",
        bookings_sql()
    ))
    .bind(&current.tenant.default_locale)
    .bind(from)
    .bind(to)
    .bind(q.space_id)
    .bind(q.kind.as_deref().filter(|k| !k.is_empty()))
    .bind(tag.clone())
    .bind(status)
    .bind(q.paid)
    .bind(q.checked_in)
    .bind(crate::actions::persons::search_words(q.q.as_deref()))
    .bind(limit)
    .bind(offset)
        },
        |r: &Counted| r.total,
    )
    .await?;
    // SQL: tipologie e tag (jsonb) distinti del periodo, per i filtri
    let (kinds, tags): (Vec<String>, Vec<String>) = crate::sql::query(
        "select coalesce((select jsonb_agg(distinct s.kind order by s.kind) from booking b
                          join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
                          where b.starts_at < $2 and b.ends_at > $1), '[]'),
                coalesce((select jsonb_agg(distinct t order by t) from booking b
                          join space s on s.tenant_id = b.tenant_id and s.id = b.space_id,
                          jsonb_array_elements_text(b.tags || s.tags) t
                          where b.starts_at < $2 and b.ends_at > $1), '[]')",
    )
    .bind(from)
    .bind(to)
    .one::<(
        crate::sql::Jsonb<Vec<String>>,
        crate::sql::Jsonb<Vec<String>>,
    )>()
    .await
    .map(|(k, t)| (k.0, t.0))?;
    Ok(Json(BookingPage {
        items: rows.into_iter().map(|r| r.row).collect(),
        total,
        page: page.page(),
        per_page: page.per_page(),
        kinds,
        tags,
    }))
}
