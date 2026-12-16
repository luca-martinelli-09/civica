//! Il codice fiscale calcolato nella registrazione delle famiglie, senza accesso.

use laravel::http::Json;

use crate::error::ErrorBody;
use crate::http::Valid;
use crate::http::handlers::family_signups::open;
use crate::http::handlers::tax_codes::{ComputedTaxCode, TaxCodeRequest, compute};
use crate::tenancy::Tenant;

/// Come `POST /tax-code`, per chi si registra. 404 se l'ente non accetta registrazioni.
#[utoipa::path(post, path = "/public/tax-code", tag = "portal", request_body = TaxCodeRequest,
    responses((status = 200, body = ComputedTaxCode),
              (status = 400, body = ErrorBody, description = "`tax_code.data_missing`, `tax_code.place_unknown`"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    tenant: Tenant,
    Valid(r): Valid<TaxCodeRequest>,
) -> laravel::Result<Json<ComputedTaxCode>> {
    open(&tenant)?;
    Ok(Json(compute(&r)?))
}
