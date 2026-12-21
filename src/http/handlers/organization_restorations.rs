//! Il ripristino di un'organizzazione dal cestino, con tutti i collegamenti.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::actions::trash::within_retention;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::Organization;
use crate::permissions::TRASH_RESTORE;

/// Ripristina un'organizzazione dal cestino, con tutti i collegamenti. Permesso `trash.restore`.
#[utoipa::path(post, path = "/organizations/{organization}/restoration", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Ripristinata"),
              (status = 404, body = ErrorBody, description = "`not_found`: non è nel cestino, è unita in un'altra o il termine è passato")))]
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
    let restored = update!(Organization::query()
        .filter(Organization::id.eq(id))
        .filter(Organization::merged_into_organization_id.is_null())
        .filter(within_retention()) {
        deleted_at: None::<laravel::time::Timestamp>,
        deleted_by_account_id: None::<Uuid>,
    })
    .await?;
    if restored == 0 {
        return Err(AppError::NotFound);
    }
    events::emit("organization.restored", "organization", id, json!({})).await?;
    Ok(())
}
