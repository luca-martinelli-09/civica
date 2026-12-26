//! I compensi registrati.

use crate::http::{Query, Valid};
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

pub use crate::actions::data::compensations::Compensation;

use crate::actions::staff::preview_of;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::engagement_compensations::{CompensationInput, units_of};
use crate::models::{Compensation as Paid, StaffPolicy};
use crate::support::time::to_naive;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CompensationQuery {
    /// Solo quelli non ancora in una distinta.
    #[serde(default)]
    pub unpaid: bool,
    #[param(nullable)]
    pub person_id: Option<Uuid>,
}

/// I compensi registrati. Permesso `staff.manage` o `payout.manage`.
#[utoipa::path(get, path = "/compensations", tag = "staff", params(CompensationQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Compensation>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<CompensationQuery>,
) -> laravel::Result<Json<Vec<Compensation>>> {
    current.authorize(StaffPolicy::view_pay, ()).await?;
    let rows = crate::actions::data::compensations::list(q.unpaid, q.person_id).await?;
    Ok(Json(rows))
}

/// Il compenso, se non è già in una distinta (`staff.paid`).
async fn unpaid(id: Uuid) -> laravel::Result<Paid> {
    let found = Paid::query()
        .filter(Paid::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if found.payout_batch_id.is_some() {
        return Err(AppError::StaffPaid.into());
    }
    Ok(found)
}

/// Modifica periodo e importo di un compenso non ancora in una distinta; senza importo si ricalcola
/// dal registro. Permesso `staff.manage`.
#[utoipa::path(put, path = "/compensations/{compensation}", tag = "staff", params(("compensation" = Uuid, Path)),
    request_body = CompensationInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`staff.paid`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<CompensationInput>,
) -> laravel::Result<NoContent> {
    if c.period_end < c.period_start || c.amount_cents.is_some_and(|a| a < 0) {
        return Err(AppError::StaffInvalid("periodo e importo".into()).into());
    }
    current.authorize(StaffPolicy::manage, ()).await?;
    let found = unpaid(id).await?;
    let p = preview_of(
        found.engagement_id,
        to_naive(c.period_start),
        to_naive(c.period_end),
    )
    .await?;
    update!(Paid::query().filter(Paid::id.eq(id)) {
        period_start: c.period_start,
        period_end: c.period_end,
        units: units_of(&p)?,
        amount_cents: c.amount_cents.unwrap_or(p.amount_cents),
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => {
            AppError::StaffInvalid("compenso del periodo già registrato".into())
        }
        _ => e.into(),
    })?;
    Ok(NoContent)
}

/// Elimina un compenso non ancora in una distinta. Permesso `staff.manage`.
#[utoipa::path(delete, path = "/compensations/{compensation}", tag = "staff", params(("compensation" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`staff.paid`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(StaffPolicy::manage, ()).await?;
    unpaid(id).await?;
    Paid::query().filter(Paid::id.eq(id)).delete().await?;
    Ok(NoContent)
}
