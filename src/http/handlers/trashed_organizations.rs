//! Il cestino delle organizzazioni: quelle ancora ripristinabili e il ripristino, come per le persone.

use laravel::http::{Json, NoContent};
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

pub use crate::actions::data::trashed_organizations::TrashedOrganization;

/// Organizzazioni nel cestino ancora ripristinabili (non quelle unite in un'altra). Permesso
/// `trash.restore`.
#[utoipa::path(get, path = "/trash/organizations", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<TrashedOrganization>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TrashedOrganization>>> {
    current.require(TRASH_RESTORE).await?;
    let rows = crate::actions::data::trashed_organizations::list().await?;
    Ok(Json(rows))
}

/// Ripristina un'organizzazione dal cestino, con tutti i collegamenti. Permesso `trash.restore`.
#[utoipa::path(post, path = "/organizations/{organization}/restore", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Ripristinata"),
              (status = 404, body = ErrorBody, description = "`not_found`: non è nel cestino, è unita in un'altra o il termine è passato")))]
pub async fn restore(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(TRASH_RESTORE).await?;
    let restored = update!(Organization::query()
        .filter(Organization::id.eq(id))
        .filter(Organization::merged_into_organization_id.is_null())
        .filter(within_retention()) {
        deleted_at: None::<laravel::time::Timestamp>,
        deleted_by_account_id: None::<Uuid>,
    })
    .await?;
    if restored == 0 {
        return Err(AppError::NotFound.into());
    }
    events::emit("organization.restored", "organization", id, json!({})).await?;
    Ok(NoContent)
}
