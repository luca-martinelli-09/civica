//! Le query di `http::handlers::dunning_policies`.

use laravel::db::{self, col, values};
use serde_json::Value;
use uuid::Uuid;

/// La politica dei solleciti dell'entità giuridica (dentro, `None` se eredita); `None` se l'entità
/// non c'è.
pub async fn legal_entity_policy(id: Uuid) -> laravel::Result<Option<Option<Value>>> {
    let row: Option<(Option<Value>,)> = db::table("legal_entity")
        .select(["dunning_policy"])
        .filter(col("id").eq(id))
        .first()
        .await?;
    Ok(row.map(|(policy,)| policy))
}

/// Imposta la politica dei solleciti della riga di `table` (null = eredita); quante righe ha toccato.
pub async fn set(table: &'static str, id: Uuid, policy: &Value) -> laravel::Result<u64> {
    db::table(table)
        .filter(col("id").eq(id))
        .update(values! { dunning_policy: Some(policy.clone()).filter(|p| !p.is_null()) })
        .await
}
