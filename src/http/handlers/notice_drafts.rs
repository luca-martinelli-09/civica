//! Una nuova versione da un'informativa, di solito quella pubblicata: la bozza con lo stesso
//! testo e la versione dopo, da correggere e pubblicare.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::notice_drafts::draft_from;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::notices::NoticeSaved;
use crate::models::{self, NoticePolicy};

/// Copia l'informativa in una bozza con la prima versione dopo libera (`2` → `3`), stessa lingua,
/// titolo, testo e regole; poi si corregge con `PATCH /notices/{notice}` o `PUT` e si pubblica.
/// Permesso `structure.manage`.
#[utoipa::path(post, path = "/notices/{notice}/draft", tag = "persons", params(("notice" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = NoticeSaved), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    notice: models::Notice,
) -> laravel::Result<Json<NoticeSaved>> {
    current.authorize(NoticePolicy::create, ()).await?;
    Ok(Json(NoticeSaved {
        id: draft_from(notice.id).await?,
    }))
}
