//! I comuni suggeriti nella registrazione delle famiglie, senza accesso.

use laravel::http::Json;

use crate::actions::places::search;
use crate::error::ErrorBody;
use crate::http::Query;
use crate::http::handlers::family_signups::open;
use crate::http::handlers::places::PlaceQuery;
use crate::tenancy::Tenant;

/// Come `GET /places`, per chi si registra. 404 se l'ente non accetta registrazioni.
#[utoipa::path(get, path = "/public/places", tag = "portal", params(PlaceQuery),
    responses((status = 200, body = Vec<String>), (status = 404, body = ErrorBody)))]
pub async fn index(
    tenant: Tenant,
    Query(q): Query<PlaceQuery>,
) -> laravel::Result<Json<Vec<String>>> {
    open(&tenant)?;
    Ok(Json(search(&q.q, 10)))
}
