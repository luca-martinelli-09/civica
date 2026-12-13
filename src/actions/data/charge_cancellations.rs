//! Le query di `http::handlers::charge_cancellations`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Blocca l'addebito e ne dà origine, se è annullato e l'incassato ripartito sulle sue rate;
/// `None` se non c'è.
pub async fn lock(charge: Uuid) -> laravel::Result<Option<(String, bool, i64)>> {
    // SQL: lucchetto sull'addebito, con l'incassato ripartito sulle sue rate (gli incassi annullati
    // o tolti dalla prima nota non contano, come in `installment_status`)
    crate::sql::query(
        "select c.source, c.cancelled_at is not null,
                coalesce((select sum(pa.amount_cents) from payment_allocation pa
                          join installment i on i.id = pa.installment_id
                          join payment y on y.id = pa.payment_id and y.status = 'succeeded'
                          where i.charge_id = c.id), 0)::bigint
         from charge c where c.id = $1 for update",
    )
    .bind(charge)
    .optional()
    .await
}

/// Annulla l'addebito e le sue rate ancora valide, con lo stesso istante e motivo.
pub async fn cancel(charge: Uuid, reason: &str) -> laravel::Result<()> {
    // SQL: addebito e rate insieme, con lo stesso istante e motivo
    crate::sql::query(
        "with c as (update charge set cancelled_at = (now() at time zone 'utc'), cancel_reason = $2
                    where id = $1 returning id)
         update installment set cancelled_at = (now() at time zone 'utc'), cancel_reason = $2
         where charge_id in (select id from c) and cancelled_at is null",
    )
    .bind(charge)
    .bind(reason)
    .exec()
    .await?;
    Ok(())
}
