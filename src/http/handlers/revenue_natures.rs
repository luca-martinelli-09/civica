//! Catalogo delle nature dell'entrata, uguale per tutti gli enti.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::data::revenue_natures::RevenueNature;
use crate::auth::CurrentAccount;
use crate::models::PricePolicy;

/// Catalogo delle nature dell'entrata, uguale per tutti gli enti. Permesso `person.read`.
#[utoipa::path(get, path = "/revenue-natures", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<RevenueNature>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<RevenueNature>>> {
    current.authorize(PricePolicy::view_any, ()).await?;
    let rows = crate::actions::data::revenue_natures::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}
