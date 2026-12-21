//! Le rate di un addebito unite in una sola, la prima.

use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

/// Unisce le rate di un addebito nella prima, con la sua scadenza: la prima prende tutto il dovuto
/// e gli incassi delle altre, che restano annullate. Le rate di mora restano a parte.
/// Permesso `payment.record`.
#[utoipa::path(post, path = "/charges/{charge}/installment-merge", tag = "money", params(("charge" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Unite"),
              (status = 404, body = ErrorBody, description = "`not_found`: addebito inesistente o annullato"),
              (status = 400, body = ErrorBody, description = "`payment.invalid`: una rata sola")))]
pub async fn store(
    current: CurrentAccount,
    Params(charge): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(PaymentPolicy::record, ()).await?;
    crate::actions::charges::merge_installments(charge).await?;
    Ok(NoContent)
}
