//! I recapiti di un'organizzazione.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::contact_points::{ContactPoint, list};
use crate::models::{self, ContactPolicy};

/// Recapiti di un'organizzazione. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/contact-points", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<ContactPoint>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    organization: models::Organization,
) -> laravel::Result<Json<Vec<ContactPoint>>> {
    current.authorize(ContactPolicy::view_any, ()).await?;
    list("organization_id", organization.id).await
}
