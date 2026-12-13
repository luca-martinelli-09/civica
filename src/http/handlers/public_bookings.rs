//! Prenotazione degli spazi senza accesso: gli spazi aperti a tutti (`booking_access = 'public'`)
//! si prenotano dalla pagina pubblica lasciando nome, cognome ed email. La scheda di chi prenota
//! nasce o si ritrova come per i biglietti; la prenotazione ha un codice casuale, e chi lo ha paga
//! online quella trattenuta. Il resto (turni, posti, prezzo, scadenza) è quello del portale.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use laravel::db;
use laravel::http::{Created, Json};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::AppState;
use crate::actions::bookings::{BookingInput, invalid, rules_of, space_of};
use crate::error::{AppError, ErrorBody};
use crate::forms::{Answers, Attendee};
use crate::models::{self, Booking};
use crate::support::time::to_utc;
use crate::tenancy::Tenant;

/// Lo spazio è aperto a tutti, altrimenti per chi non accede non esiste.
pub(crate) async fn open_to_all(space: Uuid) -> Result<(), AppError> {
    let public = models::Space::find(space).await?.is_some_and(|s| {
        s.booking_access == "public"
            && ["published", "hidden"].contains(&s.booking_status.as_str())
            && s.active
    });
    if public {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PublicBookingInput {
    pub space_id: Uuid,
    #[schema(value_type = DateTime<Utc>)]
    pub starts_at: laravel::time::Timestamp,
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
    pub tickets: Vec<crate::actions::price_lists::TicketLine>,
}

fn one() -> i32 {
    1
}

#[derive(Serialize, utoipa::ToSchema)]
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
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Valid(p): Valid<PublicBookingInput>,
) -> laravel::Result<Created<PublicBooking>> {
    open_to_all(p.space_id).await?;
    let sp = space_of(p.space_id, &tenant.default_locale).await?;
    let who = crate::actions::families::adult(p.first_name, p.last_name, p.email)?;
    let person = crate::actions::families::person_for(who).await?;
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
        consents: vec![],
        declaration: false,
    };
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let via = crate::booking_flow::Via {
        account: None,
        office: false,
        origin: &origin,
        awaiting_signature: false,
    };
    let booking = crate::booking_flow::create(&sp, &input, &[], &via).await?;
    let b = Booking::find_or_fail(booking).await?;
    let code = b.code.clone().unwrap_or_default();
    let made = PublicBooking {
        signature: crate::crypto::sign_link(tenant.id, crate::booking_flow::LINK, &code),
        code,
        space_name: sp.name,
        starts_at: to_utc(b.starts_at),
        ends_at: to_utc(b.ends_at),
        amount_cents: b.total_cents(),
        hold_expires_at: b.hold_expires_at.map(to_utc),
        status: b.status,
    };
    Ok(Created(made))
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Signed {
    /// La firma del link mandato per email.
    pub f: String,
}

/// La prenotazione del link firmato, bloccata per la modifica.
pub(crate) async fn signed(tenant: Uuid, code: &str, signature: &str) -> Result<Uuid, AppError> {
    let code = code.trim().to_uppercase();
    if !crate::crypto::link_ok(tenant, crate::booking_flow::LINK, &code, signature) {
        return Err(AppError::NotFound);
    }
    Ok(Booking::query()
        .filter(Booking::code.eq(code))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?
        .id)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ManagedBooking {
    pub code: String,
    /// Lo spazio, per scegliere fra i suoi giorni prenotabili quando si cambia data.
    pub space_id: Uuid,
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

pub(crate) async fn managed(booking: Uuid, locale: &str) -> Result<ManagedBooking, AppError> {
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
    // SQL: pagato e posto libero da sottoquery su quote, incassi e intervalli `tsrange`
    let (code, space_name, space, starts_at, ends_at, status, hold_expires_at, amount_cents, paid, reason, free): Row =
        crate::sql::query_built(&format!(
            "select b.code, coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it'), b.space_id, b.starts_at at time zone 'UTC',
                    b.ends_at at time zone 'UTC', b.status, b.hold_expires_at at time zone 'UTC', coalesce((b.rate_applied ->> 'total_cents')::bigint, 0),
                    b.charge_id is not null and not exists (select 1 from charge c where c.id in {charges} and not {paid}),
                    b.cancel_reason,
                    not exists (select 1 from space_occupation o where o.space_id = b.space_id
                                  and tsrange(o.starts_at, o.ends_at) && tsrange(b.starts_at, b.ends_at)
                                  and not (s.shared_capacity is not null and o.source = 'shared'))
                    and (s.shared_capacity is null
                         or s.shared_capacity >= b.party_size + coalesce((select sum(x.party_size) from booking x
                              where x.space_id = b.space_id and x.status in {active}
                                and tsrange(x.starts_at, x.ends_at) && tsrange(b.starts_at, b.ends_at)), 0))
             from booking b join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
             where b.id = $1",
            charges = crate::booking_shares::CHARGES_OF,
            paid = crate::booking_shares::PAID,
            active = crate::booking_flow::ACTIVE
        ))
        .bind(booking)
        .bind(locale).one()
        .await?;
    let b = Booking::find_or_fail(booking).await?;
    let slots = b
        .rate_applied
        .as_ref()
        .and_then(|r| r.get("slots"))
        .and_then(Value::as_i64)
        .map_or(1, |n| n as i32);
    let (party_size, checked_in_at) = (b.party_size, b.checked_in_at.map(to_utc));
    let rules = rules_of(space).await?;
    let cancel_until = starts_at - chrono::Duration::hours(rules.cancel_hours);
    let open = ["held", "pending", "confirmed", "waitlist"].contains(&status.as_str());
    let reschedule_until = rules
        .reschedule_hours
        .map(|h| starts_at - chrono::Duration::hours(h));
    let valid = ["pending", "confirmed"].contains(&status.as_str());
    let qr_svg = valid.then(|| qr(&code)).flatten();
    let rows: Vec<(String, String, bool)> = if valid {
        db::table("booking_pass as p")
            .select(["p.holder", "p.code"])
            .add_select([db::raw!(
                "exists (select 1 from checkin c where c.booking_pass_id = p.id and c.conflict is null)"
            )
            .alias("entered")])
            .filter(db::col("p.booking_id").eq(booking))
            .order_by("p.seq")
            .get()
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
        space_id: space,
        can_reschedule: valid
            && checked_in_at.is_none()
            && reschedule_until.is_some_and(|u| crate::support::time::now_utc() < u),
        reschedule_until,
        party_size,
        slots,
        qr_svg,
        checked_in_at,
        passes,
        can_cancel: open && crate::support::time::now_utc() < cancel_until,
        can_pay: status == "held" && amount_cents > 0,
        can_claim: status == "waitlist" && free && starts_at > crate::support::time::now_utc(),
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
    tenant: Tenant,
    Params(code): Params<String>,
    Query(q): Query<Signed>,
) -> laravel::Result<Json<ManagedBooking>> {
    let booking = signed(tenant.id, &code, &q.f).await?;
    let out = managed(booking, &tenant.default_locale).await?;
    Ok(Json(out))
}

/// Annulla dal link firmato, fino alle ore della regola prima dell'inizio. Senza accesso.
#[utoipa::path(post, path = "/public/bookings/{code}/cancel", tag = "bookings", params(("code" = String, Path), Signed),
    responses((status = 200, body = ManagedBooking), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn cancel(
    tenant: Tenant,
    Params(code): Params<String>,
    Query(q): Query<Signed>,
) -> laravel::Result<Json<ManagedBooking>> {
    let booking = signed(tenant.id, &code, &q.f).await?;
    let now = managed(booking, &tenant.default_locale).await?;
    if !now.can_cancel {
        return Err(invalid(format!(
            "si annulla fino al {}",
            now.cancel_until
                .with_timezone(&chrono_tz::Europe::Rome)
                .format("%d/%m/%Y %H:%M")
        ))
        .into());
    }
    crate::booking_flow::close(booking, "Annullata da chi ha prenotato", "cancelled").await?;
    let out = managed(booking, &tenant.default_locale).await?;
    Ok(Json(out))
}

/// Dalla lista d'attesa prende il posto liberato, se c'è ancora: online e a pagamento resta
/// trattenuta finché non paga. Senza accesso.
#[utoipa::path(post, path = "/public/bookings/{code}/claim", tag = "bookings", params(("code" = String, Path), Signed),
    responses((status = 200, body = ManagedBooking), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`space.busy`: qualcuno l'ha preso prima")))]
pub async fn claim(
    tenant: Tenant,
    Params(code): Params<String>,
    Query(q): Query<Signed>,
) -> laravel::Result<Json<ManagedBooking>> {
    let booking = signed(tenant.id, &code, &q.f).await?;
    crate::booking_flow::promote(booking, false, None).await?;
    let out = managed(booking, &tenant.default_locale).await?;
    Ok(Json(out))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RescheduleInput {
    #[schema(value_type = DateTime<Utc>)]
    pub starts_at: laravel::time::Timestamp,
}

/// Cambia data dal link firmato, fino alle ore della regola prima dell'inizio: stessi turni,
/// persone, dati e prezzo, in un orario libero e prenotabile adesso. Senza accesso.
#[utoipa::path(post, path = "/public/bookings/{code}/reschedule", tag = "bookings", params(("code" = String, Path), Signed),
    request_body = RescheduleInput,
    responses((status = 200, body = ManagedBooking), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`")))]
pub async fn reschedule(
    tenant: Tenant,
    Params(code): Params<String>,
    Query(q): Query<Signed>,
    Valid(r): Valid<RescheduleInput>,
) -> laravel::Result<Json<ManagedBooking>> {
    let booking = signed(tenant.id, &code, &q.f).await?;
    let now = managed(booking, &tenant.default_locale).await?;
    if !now.can_reschedule {
        return Err(invalid("la data non si cambia più").into());
    }
    let b = Booking::find_or_fail(booking).await?;
    let (space, party, answers) = (b.space_id, b.party_size, b.answers);
    let attendees: Vec<Attendee> =
        serde_json::from_value(b.attendees).map_err(|e| AppError::Internal(e.to_string()))?;
    let rules = rules_of(space).await?;
    let starts_at = to_utc(r.starts_at);
    let ends = starts_at + chrono::Duration::minutes(1);
    if !rules.bookable_at(starts_at, ends, false) {
        return Err(invalid(crate::booking_flow::window(&rules, false)).into());
    }
    let answers = answers.as_object().cloned().unwrap_or_default();
    let change = crate::booking_flow::Change {
        starts_at: Some(starts_at),
        slots: Some(now.slots),
        space_id: None,
        party_size: party,
        answers: &answers,
        attendees: &attendees,
        notify: true,
        confirm_price: false,
        account: None,
    };
    crate::booking_flow::change(booking, &change).await?;
    let out = managed(booking, &tenant.default_locale).await?;
    Ok(Json(out))
}
