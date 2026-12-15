//! Il pagamento online di una prenotazione trattenuta fatta senza accesso.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::Inject;

use crate::AppState;
use crate::error::{AppError, ErrorBody};
use crate::tenancy::Tenant;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BookingPaymentInput {
    pub code: String,
    /// `card` o `paypal`, fra quelli attivi; senza, il primo.
    #[serde(default)]
    pub method: Option<String>,
}

/// Paga online la prenotazione trattenuta fatta senza accesso: chi ha il codice avvia il
/// pagamento, intestato a chi ha prenotato. Senza accesso.
#[utoipa::path(post, path = "/public/booking-payments", tag = "bookings", request_body = BookingPaymentInput,
    responses((status = 201, body = crate::actions::providers::Checkout),
              (status = 400, body = ErrorBody, description = "`payment.invalid`: metodo non attivo"),
              (status = 404, body = ErrorBody, description = "`not_found`: codice sconosciuto, già pagato o scaduto")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Valid(p): Valid<BookingPaymentInput>,
) -> laravel::Result<Created<crate::actions::providers::Checkout>> {
    // la prenotazione si blocca: il worker non la fa scadere mentre il pagamento parte
    let (installment, payer, hold) =
        crate::actions::data::public_booking_payments::lock_held(&p.code.trim().to_uppercase())
            .await?
            .ok_or(AppError::NotFound)?;
    let method = super::portal_payments::online_method(&[installment], p.method.as_deref()).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let back = crate::actions::providers::link_back(tenant.id, &[installment]).await?;
    let checkout = crate::actions::providers::start(
        &state,
        tenant.id,
        None,
        payer,
        &[installment],
        &method,
        &origin,
        &back,
        // la pagina di pagamento dura quanto la prenotazione trattenuta (almeno 30 minuti)
        crate::actions::stripe::expiry_by(hold),
    )
    .await?;
    Ok(Created(checkout))
}
