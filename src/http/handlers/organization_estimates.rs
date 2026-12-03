//! Preventivi a un'organizzazione.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::http::handlers::estimates::{ESTIMATES, Estimate};
use crate::models::PaymentPolicy;

/// Preventivi a un'organizzazione, dai più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/estimates", tag = "money", params(("organization" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Estimate>)))]
pub async fn index(
    current: CurrentAccount,
    Params(organization): Params<Uuid>,
) -> laravel::Result<Json<Vec<Estimate>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: come sopra, per organizzazione
    let rows = crate::sql::query_built(&format!(
        "{ESTIMATES} where x.organization_id = $1 order by x.issued_on desc, x.number desc"
    ))
    .bind(organization)
    .all()
    .await?;
    Ok(Json(rows))
}
