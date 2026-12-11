//! Stati, condizioni e tipi di consegna dei beni: elenchi dell'ente, creati alla prima occorrenza.

use laravel::db::{self, col};
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::inventory::{LISTS, ensure_lists, items_of};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::InventoryPolicy;
use crate::sql::Fetch as _;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct AssetOption {
    pub code: String,
    pub label: String,
    pub behavior: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct AssetOptions {
    pub statuses: Vec<AssetOption>,
    pub conditions: Vec<AssetOption>,
    pub loan_kinds: Vec<AssetOption>,
    /// I luoghi dei beni, per i filtri.
    pub locations: Vec<String>,
}

/// Stati, condizioni e tipi di consegna dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-options", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = AssetOptions)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<AssetOptions>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    ensure_lists(locale).await?;
    let mut lists = vec![];
    for (code, _, _) in LISTS {
        lists.push(
            items_of(code)
                .select(["i.code"])
                .add_select([
                    db::raw!("coalesce(i.label_i18n ->> {locale}, i.label_i18n ->> 'it')")
                        .alias("label"),
                    db::raw!("i.attrs ->> 'behavior'").alias("behavior"),
                ])
                .filter(col("i.active").eq(true))
                .order_by("i.sort")
                .order_by("i.code")
                .get::<AssetOption>()
                .await?,
        );
    }
    let [statuses, conditions, loan_kinds]: [Vec<AssetOption>; 3] = lists
        .try_into()
        .map_err(|_| AppError::Internal("elenchi".into()))?;
    // SQL: i luoghi distinti dei beni
    let locations: Vec<String> = crate::sql::query(
        "select distinct location from asset where location is not null and location <> '' order by location",
    )
    .scalar_all()
    .await?;
    Ok(Json(AssetOptions {
        statuses,
        conditions,
        loan_kinds,
        locations,
    }))
}
