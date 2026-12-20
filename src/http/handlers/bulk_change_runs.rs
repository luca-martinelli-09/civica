//! L'esecuzione di una modifica in massa.

use laravel::http::Json;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::bulk::{self, BulkChange};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// Esegue l'anteprima sugli id fissati: un record cambiato dopo l'anteprima si salta
/// (`bulk.changed`). La richiesta di revisione con `values.notify` avvisa chi la vede nel portale;
/// chi non si è potuto avvisare resta applicato con `reason` `data_review.not_notified`. Permesso
/// dell'azione.
#[utoipa::path(post, path = "/bulk-changes/{change}/run", tag = "persons", params(("change" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = BulkChange), (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`bulk.not_preview`: già eseguita; `bulk.expired`: anteprima scaduta")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Params(change): Params<Uuid>,
) -> laravel::Result<Json<BulkChange>> {
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    Ok(Json(bulk::apply(&current, &origin, change).await?))
}
