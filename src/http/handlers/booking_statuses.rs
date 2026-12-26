//! Lo stato di una prenotazione: la segreteria lo cambia, anche riaprendo un'annullata.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::BookingPolicy;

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
pub async fn store(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(s): Valid<StatusInput>,
) -> laravel::Result<NoContent> {
    current.authorize(BookingPolicy::manage, ()).await?;
    if s.status == "confirmed" {
        let row = crate::models::Booking::find(booking)
            .await?
            .ok_or(crate::error::AppError::NotFound)?;
        crate::actions::booking_guardians::ensure_signed(&row, &current.tenant.default_locale)
            .await?;
    }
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
