//! La chiusura di un rapporto in corso.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Authorizable as _;
use serde_json::json;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, PersonRelationshipPolicy};
use crate::support::time::from_naive;

/// Chiude oggi un rapporto in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relationships/{person_relationship}/ending", tag = "persons", params(("person_relationship" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Chiuso"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    mut relationship: models::PersonRelationship,
) -> laravel::Result<NoContent> {
    current
        .authorize(PersonRelationshipPolicy::update, ())
        .await?;
    let today = from_naive(crate::tenancy::today().await?);
    if relationship.valid_to.is_some_and(|to| to <= today) {
        return Err(AppError::NotFound.into());
    }
    let valid_to = today.max(relationship.valid_from);
    update!(relationship { valid_to }).await?;
    events::emit(
        "relationship.ended",
        "person_relationship",
        relationship.id,
        json!({}),
    )
    .await?;
    Ok(NoContent)
}
