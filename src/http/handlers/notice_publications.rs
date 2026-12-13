//! La pubblicazione di un'informativa: ritira la versione precedente dello stesso tipo e lingua.

use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::consents::publish as publish_notice;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, NoticePolicy};

/// Pubblica l'informativa e ritira la versione precedente dello stesso tipo nella stessa lingua.
/// I consensi dati alla versione ritirata restano, segnati come "versione precedente".
/// Permesso `structure.manage`.
#[utoipa::path(post, path = "/notices/{notice}/publication", tag = "persons", params(("notice" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 409, body = ErrorBody, description = "`notice.published`")))]
// l'informativa si legge bloccata (`lock_for_update`): niente binding del modello
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let notice = models::Notice::query()
        .filter(models::Notice::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    current.authorize(NoticePolicy::update, &notice).await?;
    if notice.published_at.is_some() {
        return Err(AppError::NoticePublished.into());
    }
    let archived = crate::actions::consent_kinds::all("it")
        .await?
        .iter()
        .any(|k| k.code == notice.kind && k.archived);
    if archived {
        return Err(AppError::NoticeInvalid.into());
    }
    publish_notice(id).await?;
    Ok(NoContent)
}
