//! Le query di `http::handlers::import_mappings`.

use std::collections::HashMap;

use laravel::db::{self, col, values};
use serde::Serialize;

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct ImportMapping {
    /// `members`, `installments`, `loans`.
    pub kind: String,
    pub name: String,
    #[schema(value_type = HashMap<String, String>)]
    #[db(json)]
    pub mapping: HashMap<String, String>,
}

/// Gli abbinamenti salvati del tipo d'import, per nome.
pub async fn list(kind: &str) -> laravel::Result<Vec<ImportMapping>> {
    db::table("import_mapping")
        .select(["kind", "name", "mapping"])
        .filter(col("kind").eq(kind))
        .order_by("name")
        .get()
        .await
}

/// Salva l'abbinamento, o lo sostituisce se ce n'è uno con lo stesso nome.
pub async fn save(kind: &str, name: &str, mapping: serde_json::Value) -> laravel::Result<()> {
    db::table("import_mapping")
        .upsert(
            values! { kind: kind, name: name, mapping: mapping },
            ["tenant_id", "kind", "name"],
            ["mapping"],
        )
        .await?;
    Ok(())
}
