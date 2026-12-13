//! Il catalogo dei campi che le condizioni e gli scaglioni delle regole di prezzo possono usare.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::conditions::CatalogField;
use crate::actions::price_rules::full_catalog;
use crate::auth::CurrentAccount;
use crate::models::PricePolicy;

/// Campi che le condizioni e gli scaglioni delle regole di prezzo possono usare.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/price-rules/catalog", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<CatalogField>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<CatalogField>>> {
    current.authorize(PricePolicy::view_any, ()).await?;
    let fields = full_catalog(&current.tenant.default_locale).await?;
    Ok(Json(fields))
}
