//! La conferma di una prenotazione: la segreteria conferma o dà il posto a chi aspetta.

use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Booking as BookingRow, BookingPolicy};

/// La segreteria conferma una prenotazione in attesa, o dà il posto a chi è in lista d'attesa
/// (se l'orario è libero: resta da pagare). Permesso `payment.record`.
#[utoipa::path(post, path = "/bookings/{booking}/confirmation", tag = "bookings", params(("booking" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`); `booking.signatures_missing`: un minore ha la firma di un solo tutore e lo spazio li vuole entrambi"),
              (status = 409, body = ErrorBody, description = "`space.busy`: l'orario non è libero")))]
pub async fn store(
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
