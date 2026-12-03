//! Le categorie di bene: a beni singoli o a quantità per variante.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::inventory::invalid;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, InventoryPolicy};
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

/// Le categorie di bene. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-categories", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<AssetCategory>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<AssetCategory>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let rows = db::table("asset_category as c")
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
        .await?;
    Ok(Json(rows))
}

/// Crea o aggiorna una categoria per codice. Permesso `inventory.manage`.
#[utoipa::path(put, path = "/asset-categories", tag = "inventory", request_body = AssetCategory,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody, description = "`asset.invalid`")))]
pub async fn upsert(
    current: CurrentAccount,
    Valid(c): Valid<AssetCategory>,
) -> laravel::Result<NoContent> {
    if !["item", "stock"].contains(&c.mode.as_str()) || c.name.trim().is_empty() {
        return Err(invalid("categoria: nome e modo (singolo o a quantità)").into());
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    let list: Option<Uuid> = match c.variant_list.as_deref().filter(|l| !l.is_empty()) {
        Some(code) => Some(
            models::OptionList::query()
                .filter(models::OptionList::code.eq(code))
                .value(models::OptionList::id)
                .await?
                .ok_or_else(|| invalid(format!("elenco {code} sconosciuto")))?,
        ),
        None => None,
    };
    let locale = &current.tenant.default_locale;
    let assets = db::exists(
        db::table("asset").filter(col("asset.asset_category_id").eq(col("asset_category.id"))),
    );
    let stocks = db::exists(
        db::table("asset_stock")
            .filter(col("asset_stock.asset_category_id").eq(col("asset_category.id"))),
    );
    let used_as_other = models::AssetCategory::query()
        .filter(models::AssetCategory::code.eq(&c.code) & models::AssetCategory::mode.ne(&c.mode))
        .filter(assets | stocks)
        .exists()
        .await?;
    if used_as_other {
        return Err(invalid("una categoria con beni non cambia modo").into());
    }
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
    Ok(NoContent)
}
