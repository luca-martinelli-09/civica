//! Il pagamento online di una prenotazione trattenuta fatta senza accesso.

use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use laravel::http::Created;
use laravel::prelude::Inject;
use uuid::Uuid;

use crate::AppState;
use crate::error::{AppError, ErrorBody};
use crate::tenancy::Tenant;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BookingPaymentInput {
    pub code: String,
}

/// Paga online la prenotazione trattenuta fatta senza accesso: chi ha il codice avvia il
/// pagamento, intestato a chi ha prenotato. Senza accesso.
#[utoipa::path(post, path = "/public/booking-payments", tag = "bookings", request_body = BookingPaymentInput,
    responses((status = 201, body = crate::actions::providers::Checkout),
              (status = 404, body = ErrorBody, description = "`not_found`: codice sconosciuto, già pagato o scaduto")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Valid(p): Valid<BookingPaymentInput>,
) -> laravel::Result<Created<crate::actions::providers::Checkout>> {
    // la prenotazione si blocca: il worker non la fa scadere mentre il pagamento parte
    // SQL: join con addebito e rata, `for update of b` e la scadenza sull'ora del database
    let (installment, payer, hold): (Uuid, Uuid, DateTime<Utc>) = crate::sql::query(
        "select i.id, c.person_id, b.hold_expires_at at time zone 'UTC' from booking b
         join charge c on c.tenant_id = b.tenant_id and c.id = b.charge_id
         join installment i on i.tenant_id = c.tenant_id and i.charge_id = c.id and i.cancelled_at is null
         where b.code = $1 and b.status = 'held' and b.hold_expires_at > now()
         order by i.seq limit 1 for update of b",
    )
    .bind(p.code.trim().to_uppercase()).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let back = crate::actions::providers::link_back(tenant.id, &[installment]).await?;
    let checkout = crate::actions::providers::start(
        &state,
        tenant.id,
        None,
        payer,
        &[installment],
        "auto",
        &origin,
        &back,
        // la pagina di pagamento dura quanto la prenotazione trattenuta (almeno 30 minuti)
        crate::actions::stripe::expiry_by(hold),
    )
    .await?;
    Ok(Created(checkout))
}
