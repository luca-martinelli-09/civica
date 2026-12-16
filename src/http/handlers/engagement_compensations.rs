//! I compensi registrati di un incarico, uno per periodo.

use crate::http::Valid;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::model::create;

use crate::actions::staff::preview_of;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Compensation as Paid, StaffPolicy};
use crate::support::time::to_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CompensationInput {
    #[schema(value_type = NaiveDate)]
    pub period_start: laravel::time::civil::Date,
    #[schema(value_type = NaiveDate)]
    pub period_end: laravel::time::civil::Date,
    /// Assente = quello calcolato dal registro.
    pub amount_cents: Option<i64>,
}

/// Ore o lezioni dell'anteprima a due decimali (numeric(10,2)).
pub(crate) fn units_of(
    p: &crate::actions::staff::CompensationPreview,
) -> Result<Option<laravel::numeric::Decimal>, AppError> {
    p.units
        .map(|u| format!("{u:.2}").parse::<laravel::numeric::Decimal>())
        .transpose()
        .map_err(|e| AppError::Internal(e.to_string()))
}

/// Registra il compenso di un periodo (una volta per periodo). Permesso `staff.manage`.
#[utoipa::path(post, path = "/engagements/{engagement}/compensations", tag = "staff", params(("engagement" = Uuid, Path)),
    request_body = CompensationInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<CompensationInput>,
) -> laravel::Result<Created<Saved>> {
    if c.period_end < c.period_start || c.amount_cents.is_some_and(|a| a < 0) {
        return Err(AppError::StaffInvalid("periodo e importo".into()).into());
    }
    current.authorize(StaffPolicy::manage, ()).await?;
    let p = preview_of(id, to_naive(c.period_start), to_naive(c.period_end)).await?;
    let units = units_of(&p)?;
    let saved = create!(Paid {
        engagement_id: id,
        period_start: c.period_start,
        period_end: c.period_end,
        units,
        amount_cents: c.amount_cents.unwrap_or(p.amount_cents),
        created_by_account_id: current.id,
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => {
            AppError::StaffInvalid("compenso del periodo già registrato".into())
        }
        _ => e.into(),
    })?
    .id;
    Ok(Created(Saved { id: saved }))
}
