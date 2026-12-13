//! Stati, condizioni e tipi di consegna dei beni: elenchi dell'ente, creati alla prima occorrenza.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::data::asset_options as data;
use crate::actions::data::asset_options::AssetOption;
use crate::actions::inventory::LISTS;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::InventoryPolicy;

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
    let mut lists = vec![];
    for (code, _, _) in LISTS {
        lists.push(data::options(code, locale).await?);
    }
    let [statuses, conditions, loan_kinds]: [Vec<AssetOption>; 3] = lists
        .try_into()
        .map_err(|_| AppError::Internal("elenchi".into()))?;
    let locations = data::locations().await?;
    Ok(Json(AssetOptions {
        statuses,
        conditions,
        loan_kinds,
        locations,
    }))
}
