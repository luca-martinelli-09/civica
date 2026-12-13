//! Voci d'entrata dell'ente, ognuna con la sua natura dell'entrata del catalogo.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;

use crate::actions::prices::slug_ok;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PricePolicy;

pub use crate::actions::data::revenue_categories::RevenueCategory;

/// Voci d'entrata dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/revenue-categories", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<RevenueCategory>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<RevenueCategory>>> {
    current.authorize(PricePolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let rows = crate::actions::data::revenue_categories::list(locale).await?;
    Ok(Json(rows))
}

/// Nuova voce d'entrata, o modifica di quella con lo stesso codice. Permesso `structure.manage`.
#[utoipa::path(put, path = "/revenue-categories", tag = "money", request_body = RevenueCategory,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid`")))]
pub async fn update(
    current: CurrentAccount,
    Valid(c): Valid<RevenueCategory>,
) -> laravel::Result<NoContent> {
    if !slug_ok(&c.code) || c.name.trim().is_empty() {
        return Err(AppError::PriceInvalid("codice o nome".into()).into());
    }
    current.authorize(PricePolicy::configure, ()).await?;
    crate::actions::data::revenue_categories::upsert(
        &c.code,
        &current.tenant.default_locale,
        c.name.trim(),
        &c.revenue_nature_code,
        c.active,
    )
    .await?;
    Ok(NoContent)
}
