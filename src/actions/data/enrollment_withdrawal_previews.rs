//! Le query di `http::handlers::enrollment_withdrawal_previews`.

use chrono::NaiveDate;
use serde_json::Value;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Inizio e fine dell'offerta dell'iscrizione e la sua regola di rimborso (o del tipo), se
/// l'iscrizione c'è.
pub async fn refund_rule(
    id: Uuid,
) -> laravel::Result<Option<(Option<NaiveDate>, Option<NaiveDate>, Option<Value>)>> {
    // SQL: la regola di rimborso dell'offerta o del suo tipo (join e `coalesce`)
    crate::sql::query(
        "select o.starts_on, o.ends_on, coalesce(o.refund_policy, t.refund_policy)
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         where e.id = $1",
    )
    .bind(id)
    .optional()
    .await
}

/// Dovuto e pagato sulle voci rimborsabili, liberato e annullato dal ritiro alla data `on`.
pub async fn sums(id: Uuid, on: NaiveDate) -> laravel::Result<(i64, i64, i64, i64)> {
    // SQL: somme con `filter` sull'incassato di ogni rata
    crate::sql::query(
        "select coalesce(sum(amount_cents) filter (where refundable), 0)::bigint,
                coalesce(sum(paid) filter (where refundable), 0)::bigint,
                coalesce(sum(paid) filter (where refundable and due_date > $2), 0)::bigint,
                coalesce(sum(amount_cents - paid) filter (where due_date > $2 and (paid = 0 or refundable)), 0)::bigint
         from (select i.amount_cents, i.due_date, coalesce(op.refundable, true) as refundable,
                      coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0) as paid
               from installment i
               join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
               left join offer_price op on op.tenant_id = c.tenant_id and op.id = c.offer_price_id
               where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null) x",
    )
    .bind(id)
    .bind(on)
    .one()
    .await
}
