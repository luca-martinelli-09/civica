//! Il ripristino di una persona dal cestino.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::actions::trash::within_retention;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::Person;
use crate::permissions::TRASH_RESTORE;

/// Ripristina una persona dal cestino, con tutti i collegamenti. Permesso `trash.restore`.
#[utoipa::path(post, path = "/persons/{person}/restoration", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Ripristinata"),
              (status = 404, body = ErrorBody, description = "`not_found`: non è nel cestino o il termine è passato")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(TRASH_RESTORE).await?;
    restore(id).await?;
    Ok(NoContent)
}

/// Toglie dal cestino, se è ancora nel termine; lo usa anche il ripristino in blocco.
pub(crate) async fn restore(id: Uuid) -> Result<(), AppError> {
    let restored = update!(Person::query()
        .filter(Person::id.eq(id))
        .filter(within_retention()) {
        deleted_at: None::<laravel::time::Timestamp>,
        deleted_by_account_id: None::<Uuid>,
    })
    .await?;
    if restored == 0 {
        return Err(AppError::NotFound);
    }
    events::emit("person.restored", "person", id, json!({})).await?;
    Ok(())
}
