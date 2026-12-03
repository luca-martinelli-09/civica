//! API pubblica: le attività (offerte) dell'ente, con una chiave che ha `offers.read`.

use axum::http::HeaderMap;
use chrono::NaiveDate;
use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::api_keys::authorize;
use crate::error::ErrorBody;
use crate::sql::Fetch as _;
use crate::tenancy::Tenant;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiOffer {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub status: String,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OfferList {
    pub data: Vec<ApiOffer>,
}

/// Le attività (offerte) dell'ente. Chiave con `offers.read`.
#[utoipa::path(get, path = "/v1/offers", tag = "public-api", security(("api_key" = [])),
    responses((status = 200, body = OfferList), (status = 401, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn index(tenant: Tenant, headers: HeaderMap) -> laravel::Result<Json<OfferList>> {
    authorize(&headers, "offers.read").await?;
    // SQL: date chrono del contratto, `nulls last`
    let data = crate::sql::query(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, status, starts_on, ends_on
         from offer order by starts_on nulls last, code",
    )
    .bind(&tenant.default_locale).all()
    .await?;
    Ok(Json(OfferList { data }))
}
