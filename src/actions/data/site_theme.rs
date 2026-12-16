//! Le query di `actions::site_theme`.

use laravel::db::{self, col};
use serde_json::Value;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Il tema salvato dall'ente; `None` = quello predefinito.
pub async fn find(tenant: Uuid) -> laravel::Result<Option<Value>> {
    let theme: Option<Option<Value>> = db::table("platform.tenant")
        .select(["theme"])
        .filter(col("id").eq(tenant))
        .first()
        .await?;
    Ok(theme.flatten())
}

/// Cambia solo le voci date, lasciando le altre.
pub async fn merge(tenant: Uuid, changes: Value) -> laravel::Result<()> {
    // SQL: unione di jsonb in una sola istruzione, così colori e icona non si sovrascrivono
    crate::sql::query(
        "update platform.tenant set theme = coalesce(theme, '{}') || $2 where id = $1",
    )
    .bind(tenant)
    .bind(changes)
    .exec()
    .await?;
    Ok(())
}
