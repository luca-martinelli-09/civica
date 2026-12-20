//! API pubblica: le attività (offerte) dell'ente, con una chiave che ha `offers.read`.

use axum::http::HeaderMap;
use laravel::http::Json;
use serde::Serialize;

use crate::actions::api_keys::authorize;
use crate::error::ErrorBody;
use crate::tenancy::Tenant;

pub use crate::actions::data::api_offers::ApiOffer;

#[derive(Serialize, utoipa::ToSchema)]
pub struct OfferList {
    pub data: Vec<ApiOffer>,
}

/// Le attività (offerte) dell'ente. Chiave con `offers.read`.
#[utoipa::path(get, path = "/v1/offers", tag = "public-api", security(("api_key" = [])),
    responses((status = 200, body = OfferList), (status = 401, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn index(tenant: Tenant, headers: HeaderMap) -> laravel::Result<Json<OfferList>> {
    let allowed = authorize(&headers, "offers.read").await?;
    let data =
        crate::actions::data::api_offers::list(&tenant.default_locale, allowed.as_deref()).await?;
    Ok(Json(OfferList { data }))
}
