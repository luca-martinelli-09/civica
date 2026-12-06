//! Detrazioni del catalogo della piattaforma.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TaxRule {
    pub code: String,
    pub name: String,
    pub legal_ref: String,
    #[sqlx(json)]
    pub requires_registration: Vec<String>,
}

/// Detrazioni del catalogo della piattaforma in vigore oggi. Permesso `person.read`.
#[utoipa::path(get, path = "/tax-rules", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<TaxRule>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TaxRule>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: il catalogo della piattaforma non ha un modello
    let rows = crate::sql::query(
        "select code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, legal_ref, requires_registration
         from platform.tax_rule
         where valid_from <= (now() at time zone 'Europe/Rome')::date and (valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date) order by code",
    )
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}
