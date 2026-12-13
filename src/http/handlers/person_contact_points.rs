//! I recapiti di una persona.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::contact_points::{ContactPoint, list};
use crate::models::{self, ContactPolicy};

/// Recapiti di una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/contact-points", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<ContactPoint>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    person: models::Person,
) -> laravel::Result<Json<Vec<ContactPoint>>> {
    current.authorize(ContactPolicy::view_any, ()).await?;
    list("person_id", person.id).await
}
