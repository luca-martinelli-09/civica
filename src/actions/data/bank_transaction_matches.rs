//! Le query di `http::handlers::bank_transaction_matches`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Le rate dell'entità fra quelle date, non annullate, col residuo da incassare, bloccate.
pub async fn open_installments(ids: &[Uuid], entity: Uuid) -> laravel::Result<Vec<(Uuid, i64)>> {
    // SQL: lucchetto sulle rate (`for update of i`) col residuo dagli incassi validi
    crate::sql::query(
        "select i.id,
                i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                           join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                           where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where i.id = any($1) and c.legal_entity_id = $2 and i.cancelled_at is null
         order by i.due_date for update of i",
    )
    .bind(ids)
    .bind(entity).all()
    .await
}

/// La riga è abbinata a una spesa, a un movimento a mano o a un giroconto.
pub async fn on_ledger(id: Uuid) -> laravel::Result<bool> {
    // SQL: `num_nonnulls`
    crate::sql::query(
        "select exists (select 1 from bank_transaction where id = $1
                        and num_nonnulls(expense_id, cash_entry_id, cash_transfer_id) > 0)",
    )
    .bind(id)
    .scalar_one()
    .await
}

/// Scollega la riga dal suo movimento; dà se era abbinata, `None` se la riga non c'è.
pub async fn unmatch(id: Uuid) -> laravel::Result<Option<bool>> {
    // SQL: le quattro colonne dell'abbinamento insieme, con lo stato di prima
    crate::sql::query(
        "update bank_transaction b set payment_id = null, expense_id = null, cash_entry_id = null,
                cash_transfer_id = null, matched_at = null
         from bank_transaction old where old.tenant_id = b.tenant_id and old.id = b.id and b.id = $1
         returning num_nonnulls(old.payment_id, old.expense_id, old.cash_entry_id, old.cash_transfer_id) > 0",
    )
    .bind(id)
    .scalar_optional()
    .await
}
