//! Le modifiche in blocco dei beni singoli: ubicazione, stato o condizione. I beni consegnati non
//! cambiano stato da qui: lo cambiano la consegna e la restituzione.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::Json;
use laravel::model::update;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::batch::{self, BatchOutcome};
use crate::actions::inventory::{in_list, invalid, items_of};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, InventoryPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AssetBatch {
    pub asset_ids: Vec<Uuid>,
    /// `location` (vuota la toglie), `status` o `condition` (un codice dei loro elenchi).
    pub action: String,
    #[serde(default)]
    pub value: String,
}

/// Il comportamento della voce di stato (`on_loan`, `repair`…), se ne ha uno.
async fn behavior(code: &str) -> Result<Option<String>, AppError> {
    Ok(items_of("asset_statuses")
        .filter(col("i.code").eq(code))
        .select([db::raw!("i.attrs ->> 'behavior'").alias("behavior")])
        .first::<Option<String>>()
        .await?
        .flatten())
}

/// Cambia ubicazione, stato o condizione di più beni. Un bene consegnato non cambia stato
/// (`asset.on_loan`). Permesso `inventory.manage`.
#[utoipa::path(post, path = "/assets/batch", tag = "inventory", request_body = AssetBatch,
    security(("session" = [])),
    responses((status = 200, body = BatchOutcome),
              (status = 400, body = ErrorBody, description = "`asset.invalid` (con `detail`), `bulk.target_empty`, `bulk.too_many`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(b): Valid<AssetBatch>,
) -> laravel::Result<Json<BatchOutcome>> {
    current.authorize(InventoryPolicy::manage, ()).await?;
    let value = b.value.trim();
    match b.action.as_str() {
        "location" => {}
        "status" if in_list("asset_statuses", value).await? => {
            if behavior(value).await?.as_deref() == Some("on_loan") {
                return Err(invalid("lo stato «consegnato» lo dà la consegna").into());
            }
        }
        "condition" if in_list("asset_conditions", value).await? => {}
        _ => return Err(invalid("operazione o valore fuori dagli elenchi").into()),
    }
    let action = b.action.as_str();
    let out = batch::each(&b.asset_ids, |id| async move {
        let asset = models::Asset::query()
            .filter(models::Asset::id.eq(id))
            .lock_for_update()
            .first()
            .await?
            .ok_or(AppError::NotFound)?;
        let query = models::Asset::query().filter(models::Asset::id.eq(id));
        match action {
            "location" => {
                let location = Some(value).filter(|v| !v.is_empty());
                update!(query { location }).await?;
            }
            "status" => {
                if behavior(&asset.status).await?.as_deref() == Some("on_loan") {
                    return Err(AppError::AssetOnLoan);
                }
                update!(query { status: value }).await?;
            }
            _ => {
                update!(query { condition: value }).await?;
            }
        }
        Ok(())
    })
    .await?;
    Ok(Json(out))
}
