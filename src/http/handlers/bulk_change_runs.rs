//! L'esecuzione di una modifica in massa.

use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::bulk::{self, BulkChange};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// Esegue l'anteprima sugli id fissati: un record cambiato dopo l'anteprima si salta
/// (`bulk.changed`). Permesso dell'azione.
#[utoipa::path(post, path = "/bulk-changes/{change}/run", tag = "persons", params(("change" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = BulkChange), (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`bulk.not_preview`: già eseguita; `bulk.expired`: anteprima scaduta")))]
pub async fn store(
    current: CurrentAccount,
    Params(change): Params<Uuid>,
) -> laravel::Result<Json<BulkChange>> {
    Ok(Json(bulk::apply(&current, change).await?))
}
