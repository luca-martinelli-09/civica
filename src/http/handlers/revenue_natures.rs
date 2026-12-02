//! Catalogo delle nature dell'entrata, uguale per tutti gli enti.

use laravel::db;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::auth::CurrentAccount;
use crate::models::PricePolicy;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RevenueNature {
    pub code: String,
    pub name: String,
    /// `institutional`, `commercial`, `exempt`, `excluded`.
    pub treatment: String,
}

/// Catalogo delle nature dell'entrata, uguale per tutti gli enti. Permesso `person.read`.
#[utoipa::path(get, path = "/revenue-natures", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<RevenueNature>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<RevenueNature>>> {
    current.authorize(PricePolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let rows = db::table("platform.revenue_nature")
        .select(["code", "treatment"])
        .add_select([
            db::raw!("coalesce(name_i18n ->> {locale}, name_i18n ->> 'it')").alias("name"),
        ])
        .order_by("sort")
        .get()
        .await?;
    Ok(Json(rows))
}
