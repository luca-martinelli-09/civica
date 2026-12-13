//! Le query di `http::handlers::revenue_natures`.

use laravel::db;
use serde::Serialize;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RevenueNature {
    pub code: String,
    pub name: String,
    /// `institutional`, `commercial`, `exempt`, `excluded`.
    pub treatment: String,
}

/// Il catalogo delle nature dell'entrata, coi nomi nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<RevenueNature>> {
    db::table("platform.revenue_nature")
        .select(["code", "treatment"])
        .add_select([
            db::raw!("coalesce(name_i18n ->> {locale}, name_i18n ->> 'it')").alias("name"),
        ])
        .order_by("sort")
        .get()
        .await
}
