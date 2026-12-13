//! La restituzione di una consegna: il bene torna disponibile con la condizione al rientro.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::actions::inventory::{in_list, invalid};
use crate::actions::loans::set_status;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, AssetLoan, InventoryPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LoanReturnInput {
    #[schema(value_type = Option<NaiveDate>)]
    pub returned_on: Option<laravel::time::civil::Date>,
    pub condition_in: Option<String>,
    pub note: Option<String>,
    /// Accessori della consegna che non rientrano adesso: restano negli avvisi.
    #[serde(default)]
    pub missing_accessories: Vec<String>,
}

/// Restituzione: il bene torna disponibile con la condizione al rientro. La cauzione si rende
/// come gli altri incassi (rimborso o credito). Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/return", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    request_body = LoanReturnInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(r): Valid<LoanReturnInput>,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    if let Some(c) = &r.condition_in
        && !in_list("asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco").into());
    }
    let loan = AssetLoan::find(id).await?.ok_or(AppError::NotFound)?;
    let accessories = loan.accessory_list();
    if let Some(odd) = r
        .missing_accessories
        .iter()
        .find(|a| !accessories.contains(a))
    {
        return Err(invalid(format!("{odd} non è fra gli accessori della consegna")).into());
    }
    // restituita una volta sola: la condizione sta nella stessa istruzione che scrive
    let returned = r.returned_on;
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let done = AssetLoan::query()
        .filter(AssetLoan::id.eq(id) & AssetLoan::returned_on.is_null())
        .filter(db::raw!(
            "coalesce({returned}, (now() at time zone 'Europe/Rome')::date) >= starts_on"
        ))
        .update_values(values! {
            returned_on: db::raw!("coalesce({returned}, (now() at time zone 'Europe/Rome')::date)"),
            condition_in: &r.condition_in,
            note: db::raw!("coalesce(note || E'\\n', '') || coalesce({note}, '')"),
            accessories_missing: json!(r.missing_accessories),
        })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    if let Some(asset) = loan.asset_id {
        set_status(asset, "available").await?;
        if let Some(c) = &r.condition_in {
            update!(models::Asset::query().filter(models::Asset::id.eq(asset)) { condition: c })
                .await?;
        }
    }
    Ok(NoContent)
}
