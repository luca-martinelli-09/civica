//! La scadenza di una rata, da correggere a mano: i solleciti e il riepilogo seguono la nuova data.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Installment, PaymentPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DueDate {
    #[schema(value_type = chrono::NaiveDate)]
    pub due_date: laravel::time::civil::Date,
}

/// Cambia la scadenza di una rata non annullata. Permesso `payment.record`.
#[utoipa::path(put, path = "/installments/{installment}/due-date", tag = "money", params(("installment" = Uuid, Path)),
    request_body = DueDate, security(("session" = [])),
    responses((status = 204, description = "Cambiata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o annullata")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<DueDate>,
) -> laravel::Result<NoContent> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let changed = laravel::model::update!(Installment::query()
        .filter(Installment::id.eq(id) & Installment::cancelled_at.is_null()) {
        due_date: d.due_date,
    })
    .await?;
    if changed == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
