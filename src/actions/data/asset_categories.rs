//! Le query di `http::handlers::asset_categories`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::inventory::invalid;
use crate::error::AppError;
use crate::models;
use crate::sql::Fetch as _;

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct AssetCategory {
    pub code: String,
    pub name: String,
    /// `item` (bene singolo) o `stock` (a quantità).
    pub mode: String,
    /// Elenco di opzioni delle varianti (le taglie), per gli articoli a quantità.
    #[serde(default)]
    pub variant_list: Option<String>,
    #[serde(default = "yes")]
    pub active: bool,
    #[serde(default)]
    pub id: Option<Uuid>,
}

fn yes() -> bool {
    true
}

/// Le categorie di bene, le attive prima, coi nomi nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<AssetCategory>> {
    db::table("asset_category as c")
        .left_join(
            "option_list as l",
            col("l.id").eq(col("c.variant_option_list_id")),
        )
        .select(["c.id", "c.code"])
        .add_select([
            db::raw!("coalesce(c.name_i18n ->> {locale}, c.name_i18n ->> 'it')").alias("name"),
        ])
        .add_select(["c.mode", "l.code as variant_list", "c.active"])
        .order_by(col("c.active").desc())
        .order_by("name")
        .get()
        .await
}

/// Esiste già una categoria `code` con un altro modo e con beni o articoli.
pub async fn used_as_other(code: &str, mode: &str) -> laravel::Result<bool> {
    let assets = db::exists(
        db::table("asset").filter(col("asset.asset_category_id").eq(col("asset_category.id"))),
    );
    let stocks = db::exists(
        db::table("asset_stock")
            .filter(col("asset_stock.asset_category_id").eq(col("asset_category.id"))),
    );
    models::AssetCategory::query()
        .filter(models::AssetCategory::code.eq(code) & models::AssetCategory::mode.ne(mode))
        .filter(assets | stocks)
        .exists()
        .await
}

/// Crea o aggiorna la categoria per codice, col nome nella lingua data.
pub async fn upsert(c: &AssetCategory, locale: &str, list: Option<Uuid>) -> Result<(), AppError> {
    // SQL: upsert che fonde il nome nella lingua con le altre lingue (jsonb)
    crate::sql::query(
        "insert into asset_category (code, name_i18n, mode, variant_option_list_id, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6)
         on conflict (tenant_id, code) do update
         set name_i18n = asset_category.name_i18n || excluded.name_i18n, mode = excluded.mode,
             variant_option_list_id = excluded.variant_option_list_id, active = excluded.active",
    )
    .bind(&c.code)
    .bind(locale)
    .bind(c.name.trim())
    .bind(&c.mode)
    .bind(list)
    .bind(c.active)
    .exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => invalid("codice della categoria"),
        _ => e.into(),
    })?;
    Ok(())
}
