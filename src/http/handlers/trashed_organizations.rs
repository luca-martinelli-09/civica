//! Il cestino delle organizzazioni: quelle ancora ripristinabili e il ripristino, come per le persone.

use laravel::http::Json;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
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
