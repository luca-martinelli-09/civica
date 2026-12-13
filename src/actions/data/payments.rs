//! Le query di `http::handlers::payments`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Le rate non annullate, bloccate, col residuo e l'entità; prima le più vecchie.
pub async fn lock_open(installments: &[Uuid]) -> laravel::Result<Vec<(Uuid, i64, Uuid)>> {
    // SQL: lucchetto sulle rate (`for update of i`) col residuo dagli incassi validi
    crate::sql::query(
        "select i.id,
                i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                           join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                           where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint,
                c.legal_entity_id
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where i.id = any($1) and i.cancelled_at is null and c.cancelled_at is null
         order by i.due_date, c.created_at, i.seq
         for update of i",
    )
    .bind(installments)
    .all()
    .await
}
