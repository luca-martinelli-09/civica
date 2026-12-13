//! Detrazioni del catalogo della piattaforma.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

pub use crate::actions::data::tax_rules::TaxRule;

/// Detrazioni del catalogo della piattaforma in vigore oggi. Permesso `person.read`.
#[utoipa::path(get, path = "/tax-rules", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<TaxRule>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TaxRule>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = crate::actions::data::tax_rules::in_force(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}
