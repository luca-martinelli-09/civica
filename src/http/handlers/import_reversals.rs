//! L'annullamento di un import entro `UNDO_DAYS` giorni.

use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::imports;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::ImportPolicy;

/// Annulla un import entro `UNDO_DAYS` giorni: cancella le righe create, dall'ultima. Se una è
/// servita ad altro (un pagamento sulla rata, un'iscrizione della persona) non tocca nulla.
/// Permesso `data.import`.
#[utoipa::path(post, path = "/imports/{import}/reversal", tag = "imports", params(("import" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 409, body = ErrorBody, description = "`import.undo_blocked`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(ImportPolicy::import, ()).await?;
    imports::undo(id).await?;
    Ok(NoContent)
}
