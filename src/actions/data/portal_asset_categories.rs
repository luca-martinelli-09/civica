//! Le query di `http::handlers::portal_asset_categories`.

use laravel::db::{self, col};
use serde::Serialize;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RequestableCategory {
    pub code: String,
    pub name: String,
}

/// Le categorie di beni attive, col nome nella lingua indicata.
pub async fn list(locale: &str) -> laravel::Result<Vec<RequestableCategory>> {
    db::table("asset_category")
        .select(["code"])
        .add_select([
            db::raw!("coalesce(name_i18n ->> {locale}, name_i18n ->> 'it')").alias("name"),
        ])
        .filter(col("active").eq(true))
        .order_by("name")
        .get()
        .await
}
