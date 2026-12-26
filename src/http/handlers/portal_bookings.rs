//! Una prenotazione della famiglia dal portale: i dati, lo spazio (luogo e modulo) e le regole per
//! annullare, cambiare data e pagare. Annullare, cambiare data e prendere il posto passano dalle
//! rotte del link firmato (`public_bookings`), con la firma che il dettaglio restituisce: è lo
//! stesso link che chi ha prenotato riceve per email.

use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::booking_lists::{ListQuery, between};
use crate::actions::bookings::Booking;
use crate::actions::payment_methods::is_online;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::forms::ParticipationForm;
use crate::http::Query;
use crate::http::handlers::public_bookings::{ManagedBooking, managed};
use crate::models::Space;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalBooking {
    pub booking: Booking,
    /// Stato, regole e azioni come nella pagina del link; assente per le prenotazioni senza codice.
    pub manage: Option<ManagedBooking>,
    /// Firma del link della prenotazione: le azioni usano `/public/bookings/{code}/…?f=`.
    pub signature: Option<String>,
    pub space_code: String,
    /// Dove si trova lo spazio, come l'ha scritto la segreteria.
    pub location: Option<String>,
    /// Il modulo dello spazio, per le etichette delle risposte.
    pub form: ParticipationForm,
    /// Il dovuto si paga online dal portale; i metodi sono in `manage.payment`.
    pub pay_online: bool,
    /// Incassi della prenotazione, anche quelli liberati dall'annullo.
    pub payments: Vec<crate::actions::payments::PersonPayment>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FamilyBookingsQuery {
    #[param(value_type = chrono::DateTime<chrono::Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = chrono::DateTime<chrono::Utc>)]
    pub to: laravel::time::Timestamp,
    /// Anche le annullate e le rifiutate.
    #[serde(default)]
    pub closed: bool,
}

/// Le prenotazioni di un periodo di tutta la famiglia, in una risposta. Basta l'accesso.
#[utoipa::path(get, path = "/portal/bookings", tag = "portal", params(FamilyBookingsQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Booking>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<FamilyBookingsQuery>,
) -> laravel::Result<Json<Vec<Booking>>> {
    let family = crate::actions::portal::family(current.person_id).await?;
    let filter = ListQuery {
        from: q.from,
        to: q.to,
        closed: q.closed,
        space_id: None,
        person_id: None,
        kind: None,
        tag: None,
    };
    let people = Some(family.iter().map(|p| p.id).collect());
    let mut rows = between(&current.tenant.default_locale, &filter, people).await?;
    // le etichette sono della segreteria
    rows.iter_mut().for_each(|b| b.tags.clear());
    Ok(Json(rows))
}

/// Una prenotazione di chi accede o di un minore della sua famiglia; le altre sono 404 (anche per
/// la segreteria: nel portale il confine è la famiglia). Basta l'accesso.
#[utoipa::path(get, path = "/portal/bookings/{booking}", tag = "portal", params(("booking" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = PortalBooking), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<PortalBooking>> {
    let locale = &current.tenant.default_locale;
    let mut booking: Booking = crate::actions::data::portal_bookings::find(locale, id)
        .await?
        .ok_or(AppError::NotFound)?;
    booking.tags.clear();
    let person = crate::actions::portal::visible(current.person_id, booking.person_id).await?;
    // il link firmato cambia e annulla la prenotazione, e vale anche senza accesso
    let may_manage = person.relation != "ward" || person.can_enroll;
    let space = Space::find_or_fail(booking.space_id).await?;
    let form = serde_json::from_value(space.booking_form).unwrap_or_default();
    let (manage, signature) = match &booking.code {
        Some(code) => (
            Some(managed(id, locale).await?),
            may_manage.then(|| {
                crate::crypto::sign_link(current.tenant.id, crate::booking_flow::LINK, code)
            }),
        ),
        None => (None, None),
    };
    let pay_online = manage
        .as_ref()
        .and_then(|m: &ManagedBooking| m.payment.as_ref())
        .is_some_and(|p| p.methods.iter().any(|m| is_online(m)));
    let payments = match booking.charge_id {
        Some(charge) => crate::actions::payments::of_charge(charge).await?,
        None => vec![],
    };
    Ok(Json(PortalBooking {
        booking,
        manage,
        signature,
        space_code: space.code,
        location: space.location,
        form,
        pay_online,
        payments,
    }))
}
