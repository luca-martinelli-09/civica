//! Gli importi delle rate di un addebito cambiati a mano, con lo stesso totale.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct InstallmentAmount {
    pub id: Uuid,
    /// Il nuovo importo della rata, in centesimi: maggiore di zero e non sotto il già pagato.
    pub amount_cents: i64,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct InstallmentAmountsInput {
    /// Tutte e sole le rate non annullate dell'addebito, escluse quelle di mora.
    pub installments: Vec<InstallmentAmount>,
}

/// Cambia gli importi delle rate di un addebito tenendo lo stesso dovuto (per cambiarlo c'è
/// `PUT /charges/{charge}/amount`), senza toccare incassi né ricevute: es. 225 + 225 con la prima
/// pagata 220 diventa 220 + 230. Le scadenze si cambiano con `PUT /installments/{installment}/due-date`.
/// Permesso `payment.record`.
#[utoipa::path(put, path = "/charges/{charge}/installments", tag = "money", params(("charge" = Uuid, Path)),
    request_body = InstallmentAmountsInput, security(("session" = [])),
    responses((status = 204, description = "Cambiate"),
              (status = 404, body = ErrorBody, description = "`not_found`: addebito inesistente"),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`): addebito annullato, somma diversa dal dovuto, importo non positivo, rate che non sono tutte e sole quelle dell'addebito"),
              (status = 409, body = ErrorBody, description = "`charge.paid_beyond`: un importo è sotto il già pagato della rata")))]
pub async fn update(
    current: CurrentAccount,
    Params(charge): Params<Uuid>,
    Valid(b): Valid<InstallmentAmountsInput>,
) -> laravel::Result<NoContent> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let amounts: Vec<(Uuid, i64)> = b
        .installments
        .iter()
        .map(|i| (i.id, i.amount_cents))
        .collect();
    crate::actions::charges::set_installment_amounts(charge, &amounts).await?;
    Ok(NoContent)
}
