//! Centri di costo della prima nota.

use crate::http::Valid;
use chrono::NaiveDate;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use laravel::db;
use laravel::model::create;

use crate::actions::ledger::invalid;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, LedgerPolicy};
use crate::support::time::to_naive;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CostCenter {
    pub id: Uuid,
    /// `section`, `event`, `project`, `fundraising`.
    pub kind: String,
    pub name: String,
    pub closed_on: Option<NaiveDate>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CostCenterInput {
    pub kind: String,
    pub name: String,
}

/// I centri di costo. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/cost-centers", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = Vec<CostCenter>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<CostCenter>>> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let rows = models::CostCenter::query()
        .order_by(db::raw!("closed_on is not null"))
        .order_by(db::raw!("lower(name)"))
        .get()
        .await?
        .into_iter()
        .map(|c| CostCenter {
            id: c.id,
            kind: c.kind,
            name: c.name,
            closed_on: c.closed_on.map(to_naive),
        })
        .collect();
    Ok(Json(rows))
}

/// Un centro di costo (sezione, evento, progetto, raccolta fondi). Permesso `ledger.manage`.
#[utoipa::path(post, path = "/cost-centers", tag = "ledger", request_body = CostCenterInput,
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<CostCenterInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    if !["section", "event", "project", "fundraising"].contains(&c.kind.as_str())
        || c.name.trim().is_empty()
    {
        return Err(invalid("tipo e nome del centro di costo").into());
    }
    current.authorize(LedgerPolicy::manage, ()).await?;
    let id = create!(models::CostCenter {
        kind: &c.kind,
        name: c.name.trim(),
    })
    .await?
    .id;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}
