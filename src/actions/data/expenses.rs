//! Le query di `http::handlers::expenses`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::media::Collection;
use crate::actions::parties::Pair;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Expense {
    pub id: Uuid,
    pub has_attachment: bool,
    /// Il fornitore in anagrafica, per modificare la spesa.
    pub party_id: Option<Uuid>,
    /// Il fornitore senza scheda.
    pub supplier: Option<String>,
}

/// Riscrive i campi della spesa; dà le righe toccate.
#[allow(clippy::too_many_arguments)]
pub async fn update(
    id: Uuid,
    cash_account_id: Uuid,
    party: &Pair,
    supplier: Option<String>,
    description: &str,
    amount_cents: i64,
    paid_on: laravel::time::civil::Date,
) -> laravel::Result<u64> {
    db::table("expense")
        .filter(col("id").eq(id))
        .update(laravel::db::values! {
            cash_account_id: cash_account_id,
            organization_id: party.organization_id,
            person_id: party.person_id,
            supplier: supplier,
            description: description,
            amount_cents: amount_cents,
            paid_on: paid_on,
        })
        .await
}

/// Le spese dalla più recente, con il fornitore e se hanno il giustificativo.
pub async fn list() -> laravel::Result<Vec<Expense>> {
    // SQL: il giustificativo è una riga di media della spesa
    crate::sql::query(
        "select e.id, exists (select 1 from media x where x.model_type = $1 and x.model_id = e.id
                              and x.collection = $2) as has_attachment,
                e.party_id, e.supplier
         from expense e order by e.paid_on desc",
    )
    .bind(Collection::ExpenseAttachment.model_type())
    .bind(Collection::ExpenseAttachment.name())
    .all()
    .await
}
