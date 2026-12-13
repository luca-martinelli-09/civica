//! Le query di `http::handlers::payment_refunds`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Blocca l'incasso riuscito e ne legge entità, pagante, metodo e parte libera; `None` se non c'è.
pub async fn lock_free_part(
    payment: Uuid,
) -> laravel::Result<Option<(Uuid, Option<Uuid>, String, i64)>> {
    // SQL: lucchetto sull'incasso insieme alla parte libera, in una sola lettura
    crate::sql::query(
        "select p.legal_entity_id, p.payer_person_id, p.method,
                (p.amount_cents - coalesce((select sum(amount_cents) from payment_allocation where payment_id = p.id), 0)
                                - coalesce((select sum(amount_cents) from refund where payment_id = p.id), 0))::bigint
         from payment p where p.id = $1 and p.status = 'succeeded' for update",
    )
    .bind(payment)
    .optional()
    .await
}
