//! La chiusura di una relazione in corso di una persona: oggi.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PersonRelationPolicy};
use crate::support::time::from_naive;

/// Chiude oggi una relazione in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relations/{person_relation}/ending", tag = "persons", params(("person_relation" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Chiusa"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    mut relation: models::PersonRelation,
) -> laravel::Result<NoContent> {
    current.authorize(PersonRelationPolicy::update, ()).await?;
    let today = from_naive(crate::tenancy::today().await?);
    if relation.valid_to.is_some_and(|to| to <= today) {
        return Err(AppError::NotFound.into());
    }
    let valid_to = today.max(relation.valid_from);
    update!(relation { valid_to }).await?;
    Ok(NoContent)
}
