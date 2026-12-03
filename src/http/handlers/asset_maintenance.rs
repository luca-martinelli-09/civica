//! Le manutenzioni e le revisioni di un bene.

use crate::http::Valid;
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::inventory::invalid;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::assets::clean;
use crate::http::handlers::structure::Saved;
use crate::models::{self, InventoryPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MaintenanceInput {
    #[schema(value_type = NaiveDate)]
    pub done_on: laravel::time::civil::Date,
    pub provider: Option<String>,
    pub cost_cents: Option<i64>,
    pub outcome: Option<String>,
    #[schema(value_type = Option<NaiveDate>)]
    pub next_due: Option<laravel::time::civil::Date>,
}

/// Registra una manutenzione o una revisione. Permesso `inventory.manage`.
#[utoipa::path(post, path = "/assets/{asset}/maintenance", tag = "inventory", params(("asset" = Uuid, Path)),
    request_body = MaintenanceInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(asset): Params<Uuid>,
    Valid(m): Valid<MaintenanceInput>,
) -> laravel::Result<Created<Saved>> {
    if m.cost_cents.is_some_and(|c| c < 0) || m.next_due.is_some_and(|d| d < m.done_on) {
        return Err(invalid("costo e prossima revisione").into());
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    let done = create!(models::AssetMaintenance {
        asset_id: asset,
        done_on: m.done_on,
        provider: clean(&m.provider).map(str::to_owned),
        cost_cents: m.cost_cents,
        outcome: clean(&m.outcome).map(str::to_owned),
        next_due: m.next_due,
    })
    .await?;
    Ok(Created(Saved { id: done.id }))
}
