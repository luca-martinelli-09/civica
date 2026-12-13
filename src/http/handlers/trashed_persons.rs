//! Il cestino delle persone: quelle ancora ripristinabili e il ripristino.

use laravel::http::Json;

use crate::actions::data::trashed_persons::TrashedPerson;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::TRASH_RESTORE;

/// Persone nel cestino ancora ripristinabili. Permesso `trash.restore`.
#[utoipa::path(get, path = "/trash", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<TrashedPerson>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TrashedPerson>>> {
    current.require(TRASH_RESTORE).await?;
    let rows = crate::actions::data::trashed_persons::list().await?;
    Ok(Json(rows))
}
