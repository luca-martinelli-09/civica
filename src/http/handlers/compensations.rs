//! I compensi registrati.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

pub use crate::actions::data::compensations::Compensation;

use crate::auth::CurrentAccount;
use crate::models::StaffPolicy;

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

/// I compensi registrati. Permesso `person.read`.
#[utoipa::path(get, path = "/compensations", tag = "staff", params(CompensationQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Compensation>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<CompensationQuery>,
) -> laravel::Result<Json<Vec<Compensation>>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    let rows = crate::actions::data::compensations::list(q.unpaid, q.person_id).await?;
    Ok(Json(rows))
}
