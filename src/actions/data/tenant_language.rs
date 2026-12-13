//! Le query di `http::handlers::tenant_language`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Rende `locale` la lingua predefinita dell'ente, aggiungendola alle sue lingue.
pub async fn set_default(tenant_id: Uuid, locale: &str) -> laravel::Result<()> {
    // SQL: platform.tenant non ha un modello; `locales` è un array jsonb a cui si aggiunge la lingua
    crate::sql::query(
        "update platform.tenant set locales = case when locales @> jsonb_build_array($2::text) then locales
                                                   else locales || jsonb_build_array($2::text) end,
                default_locale = $2
         where id = $1",
    )
    .bind(tenant_id)
    .bind(locale)
    .exec()
    .await?;
    Ok(())
}
