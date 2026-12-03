//! Le categorie di beni che si possono chiedere dal portale.

use laravel::db::{self, col};
use laravel::http::Json;
use serde::Serialize;

use crate::auth::CurrentAccount;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RequestableCategory {
    pub code: String,
    pub name: String,
}

/// Le categorie di beni che si possono chiedere. Basta l'accesso.
#[utoipa::path(get, path = "/portal/asset-categories", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<RequestableCategory>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<RequestableCategory>>> {
    let locale = &current.tenant.default_locale;
    let rows = db::table("asset_category")
        .select(["code"])
        .add_select([
            db::raw!("coalesce(name_i18n ->> {locale}, name_i18n ->> 'it')").alias("name"),
        ])
        .filter(col("active").eq(true))
        .order_by("name")
        .get()
        .await?;
    Ok(Json(rows))
}
