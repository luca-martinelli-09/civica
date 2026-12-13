//! Le query di `http::handlers::revenue_categories`.

use laravel::db;
use serde::Serialize;

use crate::error::AppError;
use crate::sql::Fetch as _;

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RevenueCategory {
    pub code: String,
    pub name: String,
    /// Natura dell'entrata del catalogo.
    pub revenue_nature_code: String,
    #[serde(default = "crate::support::yes")]
    pub active: bool,
}

/// Le voci d'entrata col nome nella lingua data, per nome.
pub async fn list(locale: &str) -> laravel::Result<Vec<RevenueCategory>> {
    db::table("revenue_category")
        .select(["code", "revenue_nature_code", "active"])
        .add_select([
            db::raw!("coalesce(name_i18n ->> {locale}, name_i18n ->> 'it')").alias("name"),
        ])
        .order_by("name")
        .get()
        .await
}

/// Crea la voce d'entrata o modifica quella con lo stesso codice; una natura che non c'è è
/// `PriceInvalid`.
pub async fn upsert(
    code: &str,
    locale: &str,
    name: &str,
    nature: &str,
    active: bool,
) -> Result<(), AppError> {
    // SQL: upsert che fonde il nome nel jsonb delle lingue
    crate::sql::query(
        "insert into revenue_category (code, name_i18n, revenue_nature_code, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5)
         on conflict (tenant_id, code) do update
         set name_i18n = revenue_category.name_i18n || excluded.name_i18n,
             revenue_nature_code = excluded.revenue_nature_code, active = excluded.active",
    )
    .bind(code)
    .bind(locale)
    .bind(name)
    .bind(nature)
    .bind(active)
    .exec()
    .await
    .map_err(|_| AppError::PriceInvalid(format!("natura sconosciuta: {nature}")))?;
    Ok(())
}
