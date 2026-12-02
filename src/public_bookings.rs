//! Prenotazione degli spazi senza accesso: gli spazi aperti a tutti (`booking_access = 'public'`)
//! si prenotano dalla pagina pubblica lasciando nome, cognome ed email. La scheda di chi prenota
//! nasce o si ritrova come per i biglietti; la prenotazione ha un codice casuale, e chi lo ha paga
//! online quella trattenuta. Il resto (turni, posti, prezzo, scadenza) è quello del portale.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::bookings::{BookableSpace, BookingInput, DayQuery, Slot};
use crate::error::{AppError, ErrorBody};
use crate::forms::{Answers, Attendee};
use crate::tenancy::Tenant;

/// Gli spazi che si prenotano senza accesso; un nascosto solo chiesto per codice. Senza accesso.
#[utoipa::path(get, path = "/public/bookable-spaces", tag = "bookings", params(crate::bookings::OnlySpace),
    responses((status = 200, body = Vec<BookableSpace>)))]
pub async fn spaces(
    State(state): State<AppState>,
    tenant: Tenant,
    Query(q): Query<crate::bookings::OnlySpace>,
) -> Result<Json<Vec<BookableSpace>>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let rows = crate::bookings::bookable_spaces(
        &mut tx,
        &tenant.default_locale,
        true,
        q.space.as_deref(),
        false,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Lo spazio è aperto a tutti, altrimenti per chi non accede non esiste.
async fn open_to_all(conn: &mut sqlx::PgConnection, space: Uuid) -> Result<(), AppError> {
    let public: Option<bool> = sqlx::query_scalar(
        "select booking_access = 'public' from space where id = $1 and booking_status in ('published', 'hidden') and active",
    )
    .bind(space)
    .fetch_optional(conn)
    .await?;
    if public == Some(true) {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

/// Orari di un giorno di uno spazio aperto a tutti, col prezzo di chi non è socio. Senza accesso.
#[utoipa::path(get, path = "/public/spaces/{id}/slots", tag = "bookings", params(("id" = Uuid, Path), DayQuery),
    responses((status = 200, body = Vec<Slot>), (status = 404, body = ErrorBody)))]
pub async fn slots(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(space): Path<Uuid>,
    Query(q): Query<DayQuery>,
) -> Result<Json<Vec<Slot>>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    open_to_all(&mut tx, space).await?;
    let list = crate::bookings::slots_of(&mut tx, space, &q, false, true, false).await?;
    tx.commit().await?;
    Ok(Json(list))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PublicBookingInput {
    pub space_id: Uuid,
    pub starts_at: DateTime<Utc>,
    #[serde(default = "one")]
    pub slots: i32,
    #[serde(default = "one")]
    pub party_size: i32,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub answers: Answers,
    #[serde(default)]
    pub attendees: Vec<Attendee>,
    /// `online` o `on_site`, tra quelli ammessi dallo spazio.
    #[serde(default)]
    pub payment_method: Option<String>,
    /// In lista d'attesa sull'orario pieno, se lo spazio la ammette.
    #[serde(default)]
    pub waitlist: bool,
    /// Le tariffe scelte, se lo spazio ha un tariffario (solo quelle per tutti).
    #[serde(default)]
    pub tickets: Vec<crate::price_lists::TicketLine>,
}

fn one() -> i32 {
    1
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicBooking {
    /// Da conservare: serve per pagare.
    pub code: String,
    pub space_name: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// `held` (da pagare entro `hold_expires_at`), `pending`, `confirmed` o `waitlist`.
    pub status: String,
    pub hold_expires_at: Option<DateTime<Utc>>,
    pub amount_cents: i64,
    /// Firma del link per gestirla (`/prenotazione/<codice>?f=<firma>`).
    pub signature: String,
}

/// Prenota senza accesso uno spazio aperto a tutti: gratis è subito confermata, altrimenti resta
/// trattenuta finché chi prenota non paga online (`/public/booking-payments`). Senza accesso.
#[utoipa::path(post, path = "/public/bookings", tag = "bookings", request_body = PublicBookingInput,
    responses((status = 201, body = PublicBooking), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`")))]
pub async fn book(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: axum::http::HeaderMap,
    Json(p): Json<PublicBookingInput>,
) -> Result<(StatusCode, Json<PublicBooking>), AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    open_to_all(&mut tx, p.space_id).await?;
    let sp = crate::bookings::space_of(&mut tx, p.space_id, &tenant.default_locale).await?;
    let who = crate::families::adult(p.first_name, p.last_name, p.email)?;
    let person = crate::families::person_for(&mut tx, who).await?;
    let input = BookingInput {
        space_id: p.space_id,
        person_id: person,
        starts_at: p.starts_at,
        tickets: p.tickets.clone(),
        party_size: p.party_size,
        participants: vec![],
        split: false,
        pass_id: None,
        answers: p.answers,
        attendees: p.attendees,
        slots: p.slots,
        payment_method: p.payment_method,
        waitlist: p.waitlist,
    };
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let via = crate::booking_flow::Via {
        account: None,
        office: false,
        origin: &origin,
    };
    let booking = crate::booking_flow::create(&mut tx, &sp, &input, &[], &via).await?;
    let mut made: PublicBooking = sqlx::query_as(
        "select b.code, $2::text as space_name, b.starts_at, b.ends_at, b.status, b.hold_expires_at,
                coalesce((b.rate_applied ->> 'total_cents')::bigint, 0) as amount_cents, '' as signature
         from booking b where b.id = $1",
    )
    .bind(booking)
    .bind(&sp.name)
    .fetch_one(&mut *tx)
    .await?;
    made.signature = crate::crypto::sign_link(tenant.id, crate::booking_flow::LINK, &made.code);
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(made)))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct BookingPaymentInput {
    pub code: String,
}

/// Paga online la prenotazione trattenuta fatta senza accesso: chi ha il codice avvia il
/// pagamento, intestato a chi ha prenotato. Senza accesso.
#[utoipa::path(post, path = "/public/booking-payments", tag = "bookings", request_body = BookingPaymentInput,
    responses((status = 201, body = crate::providers::Checkout),
              (status = 404, body = ErrorBody, description = "`not_found`: codice sconosciuto, già pagato o scaduto")))]
pub async fn pay(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: axum::http::HeaderMap,
    Json(p): Json<BookingPaymentInput>,
) -> Result<(StatusCode, Json<crate::providers::Checkout>), AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    // la prenotazione si blocca: il worker non la fa scadere mentre il pagamento parte
    let (installment, payer, hold): (Uuid, Uuid, DateTime<Utc>) = sqlx::query_as(
        "select i.id, c.person_id, b.hold_expires_at from booking b
         join charge c on c.tenant_id = b.tenant_id and c.id = b.charge_id
         join installment i on i.tenant_id = c.tenant_id and i.charge_id = c.id and i.cancelled_at is null
         where b.code = $1 and b.status = 'held' and b.hold_expires_at > now()
         order by i.seq limit 1 for update of b",
    )
    .bind(p.code.trim().to_uppercase())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let checkout = crate::providers::start(
        &state,
        &mut tx,
        tenant.id,
        None,
        payer,
        &[installment],
        "auto",
        &origin,
        // la pagina di pagamento dura quanto la prenotazione trattenuta (almeno 30 minuti)
        crate::stripe::expiry_by(hold),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(checkout)))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct Signed {
    /// La firma del link mandato per email.
    pub f: String,
}

/// La prenotazione del link firmato, bloccata per la modifica.
async fn signed(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
    code: &str,
    signature: &str,
) -> Result<Uuid, AppError> {
    let code = code.trim().to_uppercase();
    if !crate::crypto::link_ok(tenant, crate::booking_flow::LINK, &code, signature) {
        return Err(AppError::NotFound);
    }
    sqlx::query_scalar("select id from booking where code = $1 for update")
        .bind(&code)
        .fetch_optional(conn)
        .await?
        .ok_or(AppError::NotFound)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ManagedBooking {
    pub code: String,
    pub space_name: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// `held`, `pending`, `confirmed`, `waitlist`, `rejected`, `cancelled` o `no_show`.
    pub status: String,
    pub hold_expires_at: Option<DateTime<Utc>>,
    pub amount_cents: i64,
    pub paid: bool,
    pub reason: Option<String>,
    /// Si annulla fino a quel momento.
    pub cancel_until: DateTime<Utc>,
    pub can_cancel: bool,
    /// Trattenuta: si paga online.
    pub can_pay: bool,
    /// In lista d'attesa e l'orario è tornato libero.
    pub can_claim: bool,
    /// Si cambia data dal link, fino a `reschedule_until`, con gli stessi turni e persone.
    pub can_reschedule: bool,
    pub reschedule_until: Option<DateTime<Utc>>,
    pub party_size: i32,
    /// Turni di fila della prenotazione.
    pub slots: i32,
    /// Il QR col codice, da mostrare all'ingresso (solo se confermata o in attesa).
    pub qr_svg: Option<String>,
    pub checked_in_at: Option<DateTime<Utc>>,
    /// I codici per persona, se lo spazio li dà: ognuno col suo QR.
    pub passes: Vec<PassView>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PassView {
    pub holder: String,
    pub code: String,
    pub qr_svg: String,
    /// Già passata da un ingresso.
    pub entered: bool,
}

fn qr(code: &str) -> Option<String> {
    qrcode::QrCode::new(code.as_bytes()).ok().map(|q| {
        q.render::<qrcode::render::svg::Color>()
            .min_dimensions(180, 180)
            .build()
    })
}

/// Le ultime informazioni della prenotazione, oltre a quelle della riga principale.
type Extra = (i32, i32, Option<DateTime<Utc>>);

async fn managed(
    conn: &mut sqlx::PgConnection,
    booking: Uuid,
    locale: &str,
) -> Result<ManagedBooking, AppError> {
    type Row = (
        String,
        String,
        Uuid,
        DateTime<Utc>,
        DateTime<Utc>,
        String,
        Option<DateTime<Utc>>,
        i64,
        bool,
        Option<String>,
        bool,
    );
    let (code, space_name, space, starts_at, ends_at, status, hold_expires_at, amount_cents, paid, reason, free): Row =
        sqlx::query_as(&format!(
            "select b.code, coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it'), b.space_id, b.starts_at, b.ends_at,
                    b.status, b.hold_expires_at, coalesce((b.rate_applied ->> 'total_cents')::bigint, 0),
                    b.charge_id is not null and not exists (select 1 from charge c where c.id in {charges} and not {paid}),
                    b.cancel_reason,
                    not exists (select 1 from space_occupation o where o.space_id = b.space_id
                                  and o.period && tstzrange(b.starts_at, b.ends_at)
                                  and not (s.shared_capacity is not null and o.source = 'shared'))
                    and (s.shared_capacity is null
                         or s.shared_capacity >= b.party_size + coalesce((select sum(x.party_size) from booking x
                              where x.space_id = b.space_id and x.status in {active}
                                and tstzrange(x.starts_at, x.ends_at) && tstzrange(b.starts_at, b.ends_at)), 0))
             from booking b join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
             where b.id = $1",
            charges = crate::booking_shares::CHARGES_OF,
            paid = crate::booking_shares::PAID,
            active = crate::booking_flow::ACTIVE
        ))
        .bind(booking)
        .bind(locale)
        .fetch_one(&mut *conn)
        .await?;
    let (party_size, slots, checked_in_at): Extra = sqlx::query_as(
        "select party_size, coalesce((rate_applied ->> 'slots')::int, 1), checked_in_at from booking where id = $1",
    )
    .bind(booking)
    .fetch_one(&mut *conn)
    .await?;
    let rules = crate::bookings::rules_of(&mut *conn, space).await?;
    let cancel_until = starts_at - chrono::Duration::hours(rules.cancel_hours);
    let open = ["held", "pending", "confirmed", "waitlist"].contains(&status.as_str());
    let reschedule_until = rules
        .reschedule_hours
        .map(|h| starts_at - chrono::Duration::hours(h));
    let valid = ["pending", "confirmed"].contains(&status.as_str());
    let qr_svg = valid.then(|| qr(&code)).flatten();
    let rows: Vec<(String, String, bool)> = if valid {
        sqlx::query_as(
            "select p.holder, p.code, exists (select 1 from checkin c where c.booking_pass_id = p.id and c.conflict is null)
             from booking_pass p where p.booking_id = $1 order by p.seq",
        )
        .bind(booking)
        .fetch_all(&mut *conn)
        .await?
    } else {
        vec![]
    };
    let passes = rows
        .into_iter()
        .filter_map(|(holder, code, entered)| {
            qr(&code).map(|qr_svg| PassView {
                holder,
                code,
                qr_svg,
                entered,
            })
        })
        .collect();
    Ok(ManagedBooking {
        can_reschedule: valid
            && checked_in_at.is_none()
            && reschedule_until.is_some_and(|u| Utc::now() < u),
        reschedule_until,
        party_size,
        slots,
        qr_svg,
        checked_in_at,
        passes,
        can_cancel: open && Utc::now() < cancel_until,
        can_pay: status == "held" && amount_cents > 0,
        can_claim: status == "waitlist" && free && starts_at > Utc::now(),
        code,
        space_name,
        starts_at,
        ends_at,
        status,
        hold_expires_at,
        amount_cents,
        paid,
        reason,
        cancel_until,
    })
}

/// La prenotazione del link firmato dell'email. Senza accesso: basta il link.
#[utoipa::path(get, path = "/public/bookings/{code}", tag = "bookings", params(("code" = String, Path), Signed),
    responses((status = 200, body = ManagedBooking), (status = 404, body = ErrorBody)))]
pub async fn show(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(code): Path<String>,
    Query(q): Query<Signed>,
) -> Result<Json<ManagedBooking>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let booking = signed(&mut tx, tenant.id, &code, &q.f).await?;
    let out = managed(&mut tx, booking, &tenant.default_locale).await?;
    tx.commit().await?;
    Ok(Json(out))
}

/// Annulla dal link firmato, fino alle ore della regola prima dell'inizio. Senza accesso.
#[utoipa::path(post, path = "/public/bookings/{code}/cancel", tag = "bookings", params(("code" = String, Path), Signed),
    responses((status = 200, body = ManagedBooking), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn cancel(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(code): Path<String>,
    Query(q): Query<Signed>,
) -> Result<Json<ManagedBooking>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let booking = signed(&mut tx, tenant.id, &code, &q.f).await?;
    let now = managed(&mut tx, booking, &tenant.default_locale).await?;
    if !now.can_cancel {
        return Err(crate::bookings::invalid(format!(
            "si annulla fino al {}",
            now.cancel_until
                .with_timezone(&chrono_tz::Europe::Rome)
                .format("%d/%m/%Y %H:%M")
        )));
    }
    crate::booking_flow::close(
        &mut tx,
        booking,
        "Annullata da chi ha prenotato",
        "cancelled",
    )
    .await?;
    let out = managed(&mut tx, booking, &tenant.default_locale).await?;
    tx.commit().await?;
    Ok(Json(out))
}

/// Dalla lista d'attesa prende il posto liberato, se c'è ancora: online e a pagamento resta
/// trattenuta finché non paga. Senza accesso.
#[utoipa::path(post, path = "/public/bookings/{code}/claim", tag = "bookings", params(("code" = String, Path), Signed),
    responses((status = 200, body = ManagedBooking), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`space.busy`: qualcuno l'ha preso prima")))]
pub async fn claim(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(code): Path<String>,
    Query(q): Query<Signed>,
) -> Result<Json<ManagedBooking>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let booking = signed(&mut tx, tenant.id, &code, &q.f).await?;
    crate::booking_flow::promote(&mut tx, booking, false, None).await?;
    let out = managed(&mut tx, booking, &tenant.default_locale).await?;
    tx.commit().await?;
    Ok(Json(out))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct SignedDay {
    /// La firma del link.
    pub f: String,
    pub day: chrono::NaiveDate,
}

/// Gli orari del giorno nello spazio della prenotazione, per cambiare data dal link firmato.
/// Senza accesso.
#[utoipa::path(get, path = "/public/bookings/{code}/slots", tag = "bookings", params(("code" = String, Path), SignedDay),
    responses((status = 200, body = Vec<Slot>), (status = 404, body = ErrorBody)))]
pub async fn reschedule_slots(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(code): Path<String>,
    Query(q): Query<SignedDay>,
) -> Result<Json<Vec<Slot>>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let booking = signed(&mut tx, tenant.id, &code, &q.f).await?;
    let (space, party): (Uuid, i32) =
        sqlx::query_as("select space_id, party_size from booking where id = $1")
            .bind(booking)
            .fetch_one(&mut *tx)
            .await?;
    let day = DayQuery {
        day: q.day,
        party: Some(party),
    };
    let list = crate::bookings::slots_of(&mut tx, space, &day, false, false, false).await?;
    tx.commit().await?;
    Ok(Json(list))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RescheduleInput {
    pub starts_at: DateTime<Utc>,
}

/// Cambia data dal link firmato, fino alle ore della regola prima dell'inizio: stessi turni,
/// persone, dati e prezzo, in un orario libero e prenotabile adesso. Senza accesso.
#[utoipa::path(post, path = "/public/bookings/{code}/reschedule", tag = "bookings", params(("code" = String, Path), Signed),
    request_body = RescheduleInput,
    responses((status = 200, body = ManagedBooking), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`")))]
pub async fn reschedule(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(code): Path<String>,
    Query(q): Query<Signed>,
    Json(r): Json<RescheduleInput>,
) -> Result<Json<ManagedBooking>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let booking = signed(&mut tx, tenant.id, &code, &q.f).await?;
    let now = managed(&mut tx, booking, &tenant.default_locale).await?;
    if !now.can_reschedule {
        return Err(crate::bookings::invalid("la data non si cambia più"));
    }
    type Current = (
        Uuid,
        i32,
        serde_json::Value,
        sqlx::types::Json<Vec<Attendee>>,
    );
    let (space, party, answers, attendees): Current = sqlx::query_as(
        "select space_id, party_size, answers, attendees from booking where id = $1",
    )
    .bind(booking)
    .fetch_one(&mut *tx)
    .await?;
    let rules = crate::bookings::rules_of(&mut tx, space).await?;
    let ends = r.starts_at + chrono::Duration::minutes(1);
    if !rules.bookable_at(r.starts_at, ends, false) {
        return Err(crate::bookings::invalid(crate::booking_flow::window(
            &rules, false,
        )));
    }
    let answers = answers.as_object().cloned().unwrap_or_default();
    let change = crate::booking_flow::Change {
        starts_at: Some(r.starts_at),
        slots: Some(now.slots),
        party_size: party,
        answers: &answers,
        attendees: &attendees.0,
    };
    crate::booking_flow::change(&mut tx, booking, &change).await?;
    let out = managed(&mut tx, booking, &tenant.default_locale).await?;
    tx.commit().await?;
    Ok(Json(out))
}
