//! Le query di `http::handlers::portal_payments`.

use laravel::db::{self, col};
use uuid::Uuid;

/// Quante delle rate date sono addebitate a una delle persone date.
pub async fn count_payable(installments: &[Uuid], persons: &[Uuid]) -> laravel::Result<u64> {
    db::table("installment as i")
        .join(
            "charge as c",
            col("c.tenant_id").eq(col("i.tenant_id")) & col("c.id").eq(col("i.charge_id")),
        )
        .filter(col("i.id").is_in(installments) & col("c.person_id").is_in(persons))
        .count()
        .await
}
