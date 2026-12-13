//! Le query di `http::handlers::fiscal_documents`.

use uuid::Uuid;

use crate::actions::receipts::CURRENT;
use crate::sql::Fetch as _;

/// Blocca la ricevuta con un incasso: l'incasso, il numero mostrato e se è in vigore e non
/// stornata; `None` se non c'è.
pub async fn lock_receipt(id: Uuid) -> laravel::Result<Option<(Uuid, String, bool)>> {
    // SQL: lucchetto sulla ricevuta in vigore e non stornata, in una sola lettura
    crate::sql::query_built(&format!(
        "select d.payment_id, d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0'),
                {CURRENT} and not exists (select 1 from fiscal_document n
                                          where n.related_document_id = d.id and n.kind = 'credit_note')
         from fiscal_document d where d.id = $1 and d.kind = 'receipt' and d.payment_id is not null
         for update"
    ))
    .bind(id)
    .optional()
    .await
}
