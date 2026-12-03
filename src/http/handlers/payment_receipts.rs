//! La ricevuta di un incasso che non l'ha ancora.

use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::receipts::{Receipt, issue};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

/// Emette la ricevuta di un incasso che non l'ha ancora. Permesso `payment.record`.
#[utoipa::path(post, path = "/payments/{payment}/receipt", tag = "money", params(("payment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 201, body = Receipt), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`receipt.exists`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(payment): Params<Uuid>,
) -> laravel::Result<Created<Receipt>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let receipt = issue(&current.tenant, payment, &origin).await?;
    Ok(Created(receipt))
}
