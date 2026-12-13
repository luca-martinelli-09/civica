//! Le query di `http::handlers::tenant_modules`.

use crate::sql::Fetch as _;

/// Salva i moduli nascosti dal menu dell'ente.
pub async fn set_hidden(tenant_id: uuid::Uuid, hidden: &[String]) -> laravel::Result<()> {
    // SQL: platform.tenant non ha un modello
    crate::sql::query("update platform.tenant set hidden_modules = $2 where id = $1")
        .bind(tenant_id)
        .bind(serde_json::json!(hidden))
        .exec()
        .await?;
    Ok(())
}
