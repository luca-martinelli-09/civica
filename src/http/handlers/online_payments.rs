//! Pagamenti online avviati dallo sportello: l'incasso in attesa e la pagina del provider.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::providers::{Checkout, start};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CheckoutInput {
    pub payer_person_id: Uuid,
    pub installment_ids: Vec<Uuid>,
    /// `stripe`, `fake` (sviluppo) o `auto`: Stripe se l'entità ha un account attivo, altrimenti
    /// il provider finto se è acceso.
    pub provider: String,
}

/// Avvia un pagamento online del residuo delle rate scelte. Permesso `payment.record`.
#[utoipa::path(post, path = "/payments/online", tag = "money", request_body = CheckoutInput,
    security(("session" = [])),
    responses((status = 201, body = Checkout), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(c): Valid<CheckoutInput>,
) -> laravel::Result<Created<Checkout>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let out = start(
        &state,
        current.tenant.id,
        Some(current.id),
        c.payer_person_id,
        &c.installment_ids,
        &c.provider,
        &origin,
        crate::actions::stripe::longest_expiry(),
    )
    .await?;
    Ok(Created(out))
}
