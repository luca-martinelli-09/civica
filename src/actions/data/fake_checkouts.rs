//! Le query di `http::handlers::fake_checkouts`.

use laravel::db::{self, col};

/// Il pagamento finto col riferimento dato: importo, chi incassa, stato.
pub async fn find(reference: &str) -> laravel::Result<Option<(i64, String, String)>> {
    db::table("payment as p")
        .join(
            "legal_entity as e",
            col("e.tenant_id").eq(col("p.tenant_id")) & col("e.id").eq(col("p.legal_entity_id")),
        )
        .select(["p.amount_cents", "e.name", "p.status"])
        .filter(col("p.provider").eq("fake") & col("p.provider_ref").eq(reference))
        .first()
        .await
}
