//! Le categorie di beni che si possono chiedere dal portale.

use laravel::http::Json;

use crate::actions::data::portal_asset_categories::RequestableCategory;
use crate::auth::CurrentAccount;

/// Le categorie di beni che si possono chiedere. Basta l'accesso.
#[utoipa::path(get, path = "/portal/asset-categories", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<RequestableCategory>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<RequestableCategory>>> {
    let locale = &current.tenant.default_locale;
    let rows = crate::actions::data::portal_asset_categories::list(locale).await?;
    Ok(Json(rows))
}
