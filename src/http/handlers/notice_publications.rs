//! La pubblicazione di un'informativa: ritira la versione precedente dello stesso tipo e lingua.

use crate::http::Query;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::consents::publish as publish_notice;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, NoticePolicy};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicationQuery {
    /// Pubblica anche se il testo ha email che non sono dell'ente.
    #[param(nullable)]
    pub accept_emails: Option<bool>,
}

/// Pubblica l'informativa e ritira la versione precedente dello stesso tipo nella stessa lingua.
/// I consensi dati alla versione ritirata restano, segnati come "versione precedente". Se il testo
/// ha email che non sono dell'ente (indirizzo delle risposte, server di posta, responsabile della
/// tutela, domini dell'ente) chiede conferma con `notice.foreign_email`, che le elenca nel
/// dettaglio: si ripete con `accept_emails=true`. Permesso `structure.manage`.
#[utoipa::path(post, path = "/notices/{notice}/publication", tag = "persons",
    params(("notice" = Uuid, Path), PublicationQuery), security(("session" = [])),
    responses((status = 204), (status = 409, body = ErrorBody, description = "`notice.published`, `notice.foreign_email`")))]
// l'informativa si legge bloccata (`lock_for_update`): niente binding del modello
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Query(q): Query<PublicationQuery>,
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
    if !q.accept_emails.unwrap_or(false) {
        let foreign = crate::actions::notice_drafts::foreign_emails(&notice.body).await?;
        if !foreign.is_empty() {
            return Err(AppError::NoticeForeignEmail(foreign.join(", ")).into());
        }
    }
    publish_notice(id).await?;
    Ok(NoContent)
}
