//! L'annullo di una modifica in massa.

use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::bulk::{self, BulkChange};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// Rimette i valori di prima; un record cambiato dopo la modifica non si tocca e si elenca
/// (`bulk.changed`). Permesso dell'azione.
#[utoipa::path(post, path = "/bulk-changes/{change}/reversal", tag = "persons", params(("change" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = BulkChange), (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`bulk.not_applied`: non eseguita o già annullata")))]
pub async fn store(
    current: CurrentAccount,
    Params(change): Params<Uuid>,
) -> laravel::Result<Json<BulkChange>> {
    Ok(Json(bulk::undo(&current, change).await?))
}
