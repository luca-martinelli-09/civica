//! Annullo di un addebito fatto a mano, con le sue rate.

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
pub struct ChargeCancellationInput {
    pub reason: String,
}

/// Annulla un addebito e le sue rate. Solo un addebito fatto a mano (o una mora, un importo
/// importato) su cui non è ripartito alcun incasso: gli altri nascono da un'iscrizione, una
/// prenotazione, un prestito o una pratica e si annullano da lì; gli incassi si annullano o si
/// spostano prima. Permesso `payment.record`.
#[utoipa::path(post, path = "/charges/{charge}/cancellation", tag = "money", params(("charge" = Uuid, Path)),
    request_body = ChargeCancellationInput, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<ChargeCancellationInput>,
) -> laravel::Result<NoContent> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let reason = c.reason.trim();
    if reason.is_empty() {
        return Err(AppError::PaymentInvalid("motivo".into()).into());
    }
    let (source, cancelled, allocated) = crate::actions::data::charge_cancellations::lock(id)
        .await?
        .ok_or(AppError::NotFound)?;
    let refuse = |why: &str| Err(AppError::PaymentInvalid(why.into()).into());
    if cancelled {
        return refuse("addebito già annullato");
    }
    if !["manual", "late_fee", "import"].contains(&source.as_str()) {
        return refuse("l'addebito nasce da un altro modulo e si annulla da lì");
    }
    if allocated > 0 {
        return refuse("ci sono incassi su questo addebito: annullali o spostali prima");
    }
    crate::actions::data::charge_cancellations::cancel(id, reason).await?;
    Ok(NoContent)
}
