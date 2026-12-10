//! Preventivi a un'organizzazione.

use laravel::http::Json;
use laravel::prelude::Params;

use crate::auth::CurrentAccount;
use crate::http::handlers::estimates::Estimate;

/// Preventivi a un'organizzazione, dai più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/estimates", tag = "money", params(("organization" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Estimate>)))]
pub async fn index(
    current: CurrentAccount,
    organization: crate::models::Organization,
) -> laravel::Result<Json<Vec<Estimate>>> {
    crate::http::handlers::party_estimates::index(current, Params(organization.id)).await
}
