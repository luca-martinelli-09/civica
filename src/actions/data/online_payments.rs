//! Le query di `http::handlers::online_payments`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Le descrizioni degli addebiti delle rate e la prenotazione che ne ha uno.
pub async fn link_details(installments: &[Uuid]) -> laravel::Result<(String, Option<Uuid>)> {
    // SQL: le descrizioni degli addebiti delle rate e la prenotazione che ne ha uno
    crate::sql::query(
        "select string_agg(distinct c.description, ', '), (array_agg(b.id) filter (where b.id is not null))[1]
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         left join booking b on b.tenant_id = c.tenant_id and b.charge_id = c.id
         where i.id = any($1)",
    )
    .bind(installments)
    .one()
    .await
}
