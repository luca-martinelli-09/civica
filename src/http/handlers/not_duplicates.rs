//! Schede segnate come persone diverse: non si propongono più come doppioni.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PersonMergePolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PersonPair {
    pub person_id: Uuid,
    pub other_person_id: Uuid,
}

/// Segna due schede come persone diverse: non si propongono più come doppioni. Permesso `person.merge`.
#[utoipa::path(post, path = "/persons/not-duplicates", tag = "persons", request_body = PersonPair,
    security(("session" = [])),
    responses((status = 204, description = "Segnate"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(pair): Valid<PersonPair>,
) -> laravel::Result<NoContent> {
    let (a, b) = if pair.person_id < pair.other_person_id {
        (pair.person_id, pair.other_person_id)
    } else {
        (pair.other_person_id, pair.person_id)
    };
    current.authorize(PersonMergePolicy::create, ()).await?;
    db::table("person_not_duplicate")
        .insert_or_ignore(values! {
            person_id: a,
            other_person_id: b,
            by_account_id: current.id,
        })
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_foreign_key_violation() || db.is_check_violation() => {
                AppError::NotFound
            }
            _ => e.into(),
        })?;
    Ok(NoContent)
}
