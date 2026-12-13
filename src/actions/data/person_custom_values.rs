//! Le query di `http::handlers::person_custom_values`.

use laravel::db::{self, values};
use serde_json::Value;
use uuid::Uuid;

/// Scrive nell'audit la lettura dei dati particolari di una persona.
pub async fn log_read(account_id: Uuid, person_id: Uuid, after: Value) -> laravel::Result<()> {
    db::table("audit_log")
        .insert(values! {
            account_id: account_id,
            action: "read",
            entity: "person",
            entity_id: person_id,
            after: after,
        })
        .await?;
    Ok(())
}
