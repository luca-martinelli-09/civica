//! Le ricevute in blocco degli incassi che non l'hanno ancora.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::batch::{self, BatchOutcome};
use crate::actions::receipts::issue;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PaymentBulkReceipts {
    pub payment_ids: Vec<Uuid>,
}

/// Emette la ricevuta di più incassi; chi l'ha già si salta con `receipt.exists`. Permesso
/// `payment.record`.
#[utoipa::path(post, path = "/payments/receipts", tag = "money", request_body = PaymentBulkReceipts,
    security(("session" = [])),
    responses((status = 200, body = BatchOutcome),
              (status = 400, body = ErrorBody, description = "`bulk.target_empty`, `bulk.too_many`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(b): Valid<PaymentBulkReceipts>,
) -> laravel::Result<Json<BatchOutcome>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let (tenant, origin) = (&current.tenant, &origin);
    let out = batch::each(&b.payment_ids, |id| async move {
        issue(tenant, id, origin).await?;
        Ok(())
    })
    .await?;
    Ok(Json(out))
}
