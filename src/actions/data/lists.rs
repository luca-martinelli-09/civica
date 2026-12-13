//! Le query di `http::handlers::lists`.

use serde_json::Value;
use uuid::Uuid;

/// Registra nel registro delle attività l'esportazione di un elenco (`after`: elenco, righe, filtri).
pub async fn audit_export(account_id: Uuid, after: Value) -> laravel::Result<u64> {
    laravel::db::table("audit_log")
        .insert(laravel::db::values! {
            account_id: account_id,
            action: "export",
            entity: "list",
            after: after,
        })
        .await
}
