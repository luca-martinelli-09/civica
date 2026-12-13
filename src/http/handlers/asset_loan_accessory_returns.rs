//! Il rientro degli accessori mancanti di una consegna già restituita.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::actions::inventory::invalid;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{AssetLoan, InventoryPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AccessoriesBack {
    /// Gli accessori mancanti che sono rientrati.
    pub accessories: Vec<String>,
}

/// Rientro di accessori mancanti di una consegna già restituita, con la data nella nota.
/// Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/accessory-returns", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    request_body = AccessoriesBack, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(a): Valid<AccessoriesBack>,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let mut loan = AssetLoan::query()
        .filter(AssetLoan::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let missing = loan.missing_list();
    if a.accessories.is_empty() || a.accessories.iter().any(|x| !missing.contains(x)) {
        return Err(invalid("accessori non mancanti in questa consegna").into());
    }
    let left: Vec<&String> = missing
        .iter()
        .filter(|x| !a.accessories.contains(x))
        .collect();
    let today = crate::tenancy::today().await?;
    let note = loan.note_with(&format!(
        "Rientrati il {}: {}",
        today.format("%d/%m/%Y"),
        a.accessories.join(", ")
    ));
    update!(loan {
        accessories_missing: json!(left),
        note,
    })
    .await?;
    Ok(NoContent)
}
