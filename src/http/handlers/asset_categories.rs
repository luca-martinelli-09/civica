//! Le categorie di bene: a beni singoli o a quantità per variante.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::data::asset_categories::AssetCategory;
use crate::actions::inventory::invalid;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, InventoryPolicy};

/// Le categorie di bene. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-categories", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<AssetCategory>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<AssetCategory>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let rows = crate::actions::data::asset_categories::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}

/// Crea o aggiorna una categoria per codice. Permesso `inventory.manage`.
#[utoipa::path(put, path = "/asset-categories", tag = "inventory", request_body = AssetCategory,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody, description = "`asset.invalid`")))]
pub async fn update(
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
    if crate::actions::data::asset_categories::used_as_other(&c.code, &c.mode).await? {
        return Err(invalid("una categoria con beni non cambia modo").into());
    }
    crate::actions::data::asset_categories::upsert(&c, &current.tenant.default_locale, list)
        .await?;
    Ok(NoContent)
}
