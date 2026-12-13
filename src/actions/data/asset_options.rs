//! Le query di `http::handlers::asset_options`.

use laravel::db::{self, col};
use serde::Serialize;

use crate::actions::inventory::items_of;
use crate::sql::Fetch as _;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct AssetOption {
    pub code: String,
    pub label: String,
    pub behavior: Option<String>,
}

/// Le voci attive dell'elenco `code`, con l'etichetta nella lingua dell'ente.
pub async fn options(code: &str, locale: &str) -> laravel::Result<Vec<AssetOption>> {
    items_of(code)
        .select(["i.code"])
        .add_select([
            db::raw!("coalesce(i.label_i18n ->> {locale}, i.label_i18n ->> 'it')").alias("label"),
            db::raw!("i.attrs ->> 'behavior'").alias("behavior"),
        ])
        .filter(col("i.active").eq(true))
        .order_by("i.sort")
        .order_by("i.code")
        .get::<AssetOption>()
        .await
}

/// I luoghi distinti dei beni.
pub async fn locations() -> laravel::Result<Vec<String>> {
    // SQL: i luoghi distinti dei beni
    crate::sql::query(
        "select distinct location from asset where location is not null and location <> '' order by location",
    )
    .scalar_all()
    .await
}
