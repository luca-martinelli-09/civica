//! Gli articoli a quantità (per categoria, sezione, variante e ubicazione), col disponibile
//! calcolato dalle consegne aperte.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::row;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::data::asset_stocks::StockRow;
use crate::actions::inventory::invalid;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, InventoryPolicy, OptionItem};

/// Gli articoli a quantità, col disponibile. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-stocks", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<StockRow>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<StockRow>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let rows = crate::actions::data::asset_stocks::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct StockInput {
    pub category: String,
    pub section_id: Uuid,
    #[serde(default)]
    pub variant: String,
    #[serde(default)]
    pub location: String,
    pub quantity_total: i32,
}

/// Crea o aggiorna la quantità di un articolo (categoria, sezione, variante, ubicazione); non
/// scende sotto quanto è in consegna. Permesso `inventory.manage`.
#[utoipa::path(put, path = "/asset-stocks", tag = "inventory", request_body = StockInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn upsert(
    current: CurrentAccount,
    Valid(s): Valid<StockInput>,
) -> laravel::Result<NoContent> {
    if s.quantity_total < 0 {
        return Err(invalid("quantità").into());
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    let category = models::AssetCategory::first_where(models::AssetCategory::code.eq(&s.category))
        .await?
        .ok_or_else(|| invalid(format!("categoria {} sconosciuta", s.category)))?;
    if category.mode != "stock" {
        return Err(invalid("una categoria a beni singoli non ha quantità").into());
    }
    let variant_ok = match category.variant_option_list_id {
        Some(list) => {
            OptionItem::query()
                .filter(OptionItem::option_list_id.eq(list) & OptionItem::code.eq(&s.variant))
                .exists()
                .await?
        }
        None => s.variant.is_empty(),
    };
    if !variant_ok {
        return Err(invalid(format!("variante {} fuori dall'elenco", s.variant)).into());
    }
    let location = s.location.trim();
    let lent =
        crate::actions::data::asset_stocks::lent(category.id, s.section_id, &s.variant, location)
            .await?;
    if i64::from(s.quantity_total) < lent {
        return Err(invalid(format!("{lent} sono in consegna")).into());
    }
    models::AssetStock::upsert(
        [row!(models::AssetStock {
            asset_category_id: category.id,
            section_id: s.section_id,
            variant: &s.variant,
            location,
            quantity_total: s.quantity_total,
        })],
        (
            models::AssetStock::tenant_id,
            models::AssetStock::asset_category_id,
            models::AssetStock::section_id,
            models::AssetStock::variant,
            models::AssetStock::location,
        ),
        [models::AssetStock::quantity_total],
    )
    .await?;
    Ok(NoContent)
}
