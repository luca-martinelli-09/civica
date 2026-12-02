//! Voci d'entrata dell'ente, ognuna con la sua natura dell'entrata del catalogo.

use crate::sql::Fetch as _;
use laravel::db;
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Valid};
use serde::Serialize;

use crate::actions::prices::slug_ok;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PricePolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RevenueCategory {
    pub code: String,
    pub name: String,
    /// Natura dell'entrata del catalogo.
    pub revenue_nature_code: String,
    #[serde(default = "crate::http::handlers::option_lists::yes")]
    pub active: bool,
}

/// Voci d'entrata dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/revenue-categories", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<RevenueCategory>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<RevenueCategory>>> {
    current.authorize(PricePolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let rows = db::table("revenue_category")
        .select(["code", "revenue_nature_code", "active"])
        .add_select([
            db::raw!("coalesce(name_i18n ->> {locale}, name_i18n ->> 'it')").alias("name"),
        ])
        .order_by("name")
        .get()
        .await?;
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
    // SQL: upsert che fonde il nome nel jsonb delle lingue
    crate::sql::query(
        "insert into revenue_category (code, name_i18n, revenue_nature_code, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5)
         on conflict (tenant_id, code) do update
         set name_i18n = revenue_category.name_i18n || excluded.name_i18n,
             revenue_nature_code = excluded.revenue_nature_code, active = excluded.active",
    )
    .bind(&c.code)
    .bind(&current.tenant.default_locale)
    .bind(c.name.trim())
    .bind(&c.revenue_nature_code)
    .bind(c.active)
    .exec()
    .await
    .map_err(|_| {
        AppError::PriceInvalid(format!("natura sconosciuta: {}", c.revenue_nature_code))
    })?;
    Ok(NoContent)
}
