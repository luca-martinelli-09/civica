//! Le query di `http::handlers::payment_voids`.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Entità, pagante, metodo, importo, provider, chiusura di cassa, chi l'ha registrato, rimborsato.
pub type VoidRow = (
    Uuid,
    Option<Uuid>,
    String,
    i64,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    i64,
);

/// L'incasso concluso, bloccato, col rimborsato.
pub async fn lock(id: Uuid) -> laravel::Result<Option<VoidRow>> {
    // SQL: prima il lucchetto, poi la lettura: in una sola istruzione un rimborso salvato mentre si
    // aspetta il lucchetto non si vedrebbe
    crate::sql::query("select 1 from payment where id = $1 for update")
        .bind(id)
        .exec()
        .await?;
    crate::sql::query(
        "select legal_entity_id, payer_person_id, method, amount_cents, provider, cash_closing_id,
                    recorded_by_account_id,
                    (select coalesce(sum(amount_cents), 0) from refund r where r.payment_id = p.id)::bigint
             from payment p where id = $1 and status = 'succeeded' for update",
    )
    .bind(id)
    .optional()
    .await
}

/// Il movimento dell'estratto conto abbinato all'incasso torna da abbinare.
pub async fn unmatch_bank(payment: Uuid) -> laravel::Result<u64> {
    db::table("bank_transaction")
        .filter(col("payment_id").eq(payment))
        .update(values! { payment_id: None::<Uuid>, matched_at: None::<laravel::time::Timestamp> })
        .await
}
