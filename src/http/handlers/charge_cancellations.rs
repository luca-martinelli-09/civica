//! Annullo di un addebito fatto a mano, con le sue rate.

use crate::http::Valid;
use crate::sql::Fetch as _;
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
    // SQL: lucchetto sull'addebito, con l'incassato ripartito sulle sue rate (gli incassi annullati
    // o tolti dalla prima nota non contano, come in `installment_status`)
    let (source, cancelled, allocated): (String, bool, i64) = crate::sql::query(
        "select c.source, c.cancelled_at is not null,
                coalesce((select sum(pa.amount_cents) from payment_allocation pa
                          join installment i on i.id = pa.installment_id
                          join payment y on y.id = pa.payment_id and y.status = 'succeeded'
                          where i.charge_id = c.id), 0)::bigint
         from charge c where c.id = $1 for update",
    )
    .bind(id)
    .optional()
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
    // SQL: addebito e rate insieme, con lo stesso istante e motivo
    crate::sql::query(
        "with c as (update charge set cancelled_at = (now() at time zone 'utc'), cancel_reason = $2
                    where id = $1 returning id)
         update installment set cancelled_at = (now() at time zone 'utc'), cancel_reason = $2
         where charge_id in (select id from c) and cancelled_at is null",
    )
    .bind(id)
    .bind(reason)
    .exec()
    .await?;
    Ok(NoContent)
}
