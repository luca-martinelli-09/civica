//! Le etichette dei beni da stampare, col QR.

use crate::http::Query;
use axum::http::HeaderMap;
use laravel::db::{self, col};
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use serde::Serialize;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::http::handlers::assets::{asset_url, qr};
use crate::models::InventoryPolicy;

#[derive(Serialize, utoipa::ToSchema)]
pub struct AssetLabel {
    pub code: String,
    pub name: String,
    pub qr_svg: String,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LabelsQuery {
    /// Solo i beni di questa ubicazione; assente = tutti.
    #[param(nullable)]
    pub location: Option<String>,
}

/// Le etichette da stampare, col QR di ogni bene. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-labels", tag = "inventory", params(LabelsQuery), security(("session" = [])),
    responses((status = 200, body = Vec<AssetLabel>)))]
pub async fn index(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Query(q): Query<LabelsQuery>,
) -> laravel::Result<Json<Vec<AssetLabel>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let location = q.location.as_deref().filter(|l| !l.is_empty());
    let rows: Vec<(String, String)> = db::table("asset")
        .select(["code", "name"])
        .filter(col("disposed_on").is_null())
        .filter(location.map(|l| col("location").eq(l)))
        .order_by("code")
        .get()
        .await?;
    let labels = rows
        .into_iter()
        .map(|(code, name)| {
            Ok(AssetLabel {
                qr_svg: qr(&asset_url(&headers, state.secure_cookies, &code), 80)?,
                code,
                name,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(Json(labels))
}
