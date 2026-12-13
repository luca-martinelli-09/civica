//! Le query di `http::handlers::custom_field_groups`.

use laravel::db::{self, col, values};
use uuid::Uuid;

/// L'id della categoria di beni con quel codice, se c'è.
pub async fn asset_category_id(code: &str) -> laravel::Result<Option<Uuid>> {
    db::table("asset_category")
        .filter(col("code").eq(code))
        .value("id")
        .await
}

/// A chi vale ora il gruppo (`entity`), se il gruppo c'è.
pub async fn entity(group: Uuid) -> laravel::Result<Option<String>> {
    db::table("custom_field_group")
        .filter(col("id").eq(group))
        .value("entity")
        .await
}

/// Se il gruppo ha campi di dati particolari.
pub async fn has_special(group: Uuid) -> laravel::Result<bool> {
    db::table("custom_field_def")
        .filter(col("group_id").eq(group) & col("privacy_class").eq("special"))
        .exists()
        .await
}

/// Cambia a chi vale il gruppo.
pub async fn set_entity(group: Uuid, entity: &str) -> laravel::Result<()> {
    db::table("custom_field_group")
        .filter(col("id").eq(group))
        .update(values! { entity: entity })
        .await?;
    Ok(())
}
