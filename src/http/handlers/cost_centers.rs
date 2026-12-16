//! Centri di costo della prima nota.

use crate::http::Valid;
use chrono::NaiveDate;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::db;
use laravel::model::{create, update as save};

use crate::actions::ledger::invalid;
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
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
    /// Da quel giorno non si usa più; assente = aperto.
    #[schema(value_type = Option<NaiveDate>)]
    pub closed_on: Option<laravel::time::civil::Date>,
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

fn check(c: &CostCenterInput) -> Result<(), AppError> {
    if !["section", "event", "project", "fundraising"].contains(&c.kind.as_str())
        || c.name.trim().is_empty()
    {
        return Err(invalid("tipo e nome del centro di costo"));
    }
    Ok(())
}

/// Un centro di costo (sezione, evento, progetto, raccolta fondi). Permesso `ledger.manage`.
#[utoipa::path(post, path = "/cost-centers", tag = "ledger", request_body = CostCenterInput,
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<CostCenterInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    check(&c)?;
    current.authorize(LedgerPolicy::manage, ()).await?;
    let id = create!(models::CostCenter {
        kind: &c.kind,
        name: c.name.trim(),
        closed_on: c.closed_on,
    })
    .await?
    .id;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}

/// Elimina un centro di costo senza movimenti né rendiconti. Permesso `ledger.manage`.
#[utoipa::path(delete, path = "/cost-centers/{cost_center}", tag = "ledger", params(("cost_center" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`cost_center.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    removals::refuse_if_linked(
        "financial_statement",
        "cost_center_id",
        id,
        "cost_center.in_use",
    )
    .await?;
    removals::remove("cost_center", id, "cost_center.in_use").await?;
    Ok(NoContent)
}

/// Modifica un centro di costo, anche per chiuderlo o riaprirlo. Permesso `ledger.manage`.
#[utoipa::path(put, path = "/cost-centers/{cost_center}", tag = "ledger", params(("cost_center" = Uuid, Path)),
    request_body = CostCenterInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    mut center: models::CostCenter,
    Valid(c): Valid<CostCenterInput>,
) -> laravel::Result<NoContent> {
    check(&c)?;
    current.authorize(LedgerPolicy::manage, ()).await?;
    save!(center {
        kind: &c.kind,
        name: c.name.trim(),
        closed_on: c.closed_on,
    })
    .await?;
    Ok(NoContent)
}
