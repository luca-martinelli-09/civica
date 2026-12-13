//! Le query di `http::handlers::staff_roles`.

use laravel::db::{self, col};
use serde::Serialize;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct StaffRole {
    pub code: String,
    pub label: String,
}

/// I ruoli dello staff attivi, con le etichette nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<StaffRole>> {
    db::table("option_item as i")
        .join("option_list as l", col("l.id").eq(col("i.option_list_id")))
        .select(["i.code"])
        .add_select([
            db::raw!("coalesce(i.label_i18n ->> {locale}, i.label_i18n ->> 'it')").alias("label"),
        ])
        .filter(col("l.code").eq("staff_roles") & col("i.active").eq(true))
        .order_by("i.sort")
        .order_by("i.code")
        .get()
        .await
}
