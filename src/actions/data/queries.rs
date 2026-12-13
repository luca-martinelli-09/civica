//! Le query di `http::handlers::queries`.

use uuid::Uuid;

/// Registra un'esportazione con una richiesta nel registro delle attività.
pub async fn log_export(account: Uuid, after: serde_json::Value) -> laravel::Result<()> {
    laravel::db::table("audit_log")
        .insert(laravel::db::values! {
            account_id: account,
            action: "export",
            entity: "query",
            after: after,
        })
        .await?;
    Ok(())
}
