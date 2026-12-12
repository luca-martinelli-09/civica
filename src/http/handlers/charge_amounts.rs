//! Il dovuto di un addebito cambiato a mano: un importo nuovo, uno sconto o «gratis», col motivo.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ChargeAmountInput {
    /// Il nuovo dovuto dell'addebito, in centesimi (0 con `write_off`).
    pub amount_cents: i64,
    /// `modification` (importo nuovo), `discount` (sconto: meno di prima) o `write_off` (gratis).
    pub kind: String,
    pub reason: String,
}

/// Cambia il dovuto di un addebito, di qualunque origine, finché nessun suo incasso ha una
/// ricevuta o una fattura e il nuovo importo non è sotto il già pagato: le rate seguono e resta
/// una rettifica col motivo. Permesso `payment.record`.
#[utoipa::path(put, path = "/charges/{charge}/amount", tag = "money", params(("charge" = Uuid, Path)),
    request_body = ChargeAmountInput, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`charge.documented`: un incasso ha la ricevuta o la fattura, si usa la nota di credito; `charge.paid_beyond`: il nuovo importo è sotto il pagato")))]
pub async fn update(
    current: CurrentAccount,
    Params(charge): Params<Uuid>,
    Valid(c): Valid<ChargeAmountInput>,
) -> laravel::Result<NoContent> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let reason = c.reason.trim();
    if reason.is_empty() || reason.chars().count() > 200 {
        return Err(AppError::PaymentInvalid("motivo".into()).into());
    }
    crate::actions::charges::change_total(charge, c.amount_cents, &c.kind, reason, current.id)
        .await?;
    Ok(NoContent)
}
