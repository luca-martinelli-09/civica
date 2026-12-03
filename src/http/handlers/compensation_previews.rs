//! Il compenso di un periodo calcolato dal registro (lezioni e minuti svolti).

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::staff::{CompensationPreview, preview_of};
use crate::auth::CurrentAccount;
use crate::models::StaffPolicy;
use crate::support::time::to_naive;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Period {
    #[param(value_type = NaiveDate)]
    pub from: laravel::time::civil::Date,
    #[param(value_type = NaiveDate)]
    pub to: laravel::time::civil::Date,
}

/// Il compenso di un periodo calcolato dal registro, da controllare prima di salvarlo.
/// Permesso `staff.manage`.
#[utoipa::path(get, path = "/engagements/{engagement}/compensation-preview", tag = "staff", params(("engagement" = Uuid, Path), Period),
    security(("session" = [])), responses((status = 200, body = CompensationPreview)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Query(p): Query<Period>,
) -> laravel::Result<Json<CompensationPreview>> {
    current.authorize(StaffPolicy::manage, ()).await?;
    let out = preview_of(id, to_naive(p.from), to_naive(p.to)).await?;
    Ok(Json(out))
}
