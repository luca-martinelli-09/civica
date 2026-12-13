//! Le query di `http::handlers::tax_rules`.

use serde::Serialize;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TaxRule {
    pub code: String,
    pub name: String,
    pub legal_ref: String,
    #[sqlx(json)]
    pub requires_registration: Vec<String>,
}

/// Le detrazioni del catalogo in vigore oggi, coi nomi nella lingua data.
pub async fn in_force(locale: &str) -> laravel::Result<Vec<TaxRule>> {
    // SQL: il catalogo della piattaforma non ha un modello
    crate::sql::query(
        "select code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, legal_ref, requires_registration
         from platform.tax_rule
         where valid_from <= (now() at time zone 'Europe/Rome')::date and (valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date) order by code",
    )
    .bind(locale).all()
    .await
}
