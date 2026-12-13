//! Il cestino delle persone: quelle ancora ripristinabili e il ripristino.

use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::actions::data::trashed_persons::TrashedPerson;
use crate::actions::trash::within_retention;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::Person;
use crate::permissions::TRASH_RESTORE;

/// Persone nel cestino ancora ripristinabili. Permesso `trash.restore`.
#[utoipa::path(get, path = "/trash", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<TrashedPerson>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TrashedPerson>>> {
    current.require(TRASH_RESTORE).await?;
    let rows = crate::actions::data::trashed_persons::list().await?;
    Ok(Json(rows))
}

/// Ripristina una persona dal cestino, con tutti i collegamenti. Permesso `trash.restore`.
#[utoipa::path(post, path = "/persons/{person}/restore", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Ripristinata"),
              (status = 404, body = ErrorBody, description = "`not_found`: non è nel cestino o il termine è passato")))]
pub async fn restore(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(TRASH_RESTORE).await?;
    let restored = update!(Person::query()
        .filter(Person::id.eq(id))
        .filter(within_retention()) {
        deleted_at: None::<laravel::time::Timestamp>,
        deleted_by_account_id: None::<Uuid>,
    })
    .await?;
    if restored == 0 {
        return Err(AppError::NotFound.into());
    }
    events::emit("person.restored", "person", id, json!({})).await?;
    Ok(NoContent)
}
