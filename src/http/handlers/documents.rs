//! Un documento registrato: la verifica della segreteria o la cancellazione di uno sbagliato.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::models::{DocumentStatus, PersonDocument as Document, PersonDocumentPolicy};

/// Segna un documento come verificato dalla segreteria. Permesso `person.write`.
#[utoipa::path(post, path = "/documents/{document}/verify", tag = "persons", params(("document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Verificato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn verify(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let mut document = Document::find_or_fail(id).await?;
    current
        .authorize(PersonDocumentPolicy::update, &document)
        .await?;
    update!(document {
        status: DocumentStatus::Verified,
        verified_by_account_id: current.id,
        verified_at: laravel::now().timestamp(),
        rejection_reason: None::<String>,
    })
    .await?;
    Ok(NoContent)
}

/// Toglie un documento registrato per errore. Permesso `person.write`.
#[utoipa::path(delete, path = "/documents/{document}", tag = "persons", params(("document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let document = Document::find_or_fail(id).await?;
    current
        .authorize(PersonDocumentPolicy::update, &document)
        .await?;
    document.delete().await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DocumentUpdate {
    /// Indirizzo https al posto del file; vuoto o nullo lo toglie.
    pub link_url: Option<String>,
    /// Nascosto alla famiglia nel portale.
    pub portal_hidden: bool,
}

/// Il link normalizzato: https, con un host, al più 2048 caratteri; vuoto vale nessun link.
fn clean_link(raw: Option<&str>) -> Result<Option<String>, AppError> {
    let raw = raw.map(str::trim).unwrap_or_default();
    if raw.is_empty() {
        return Ok(None);
    }
    let url = reqwest::Url::parse(raw).map_err(|_| AppError::LinkInvalid)?;
    if url.scheme() != "https" || url.host_str().is_none() || url.as_str().len() > 2048 {
        return Err(AppError::LinkInvalid);
    }
    Ok(Some(url.as_str().to_owned()))
}

/// Mette o toglie il link di un documento e lo mostra o nasconde nel portale. Un documento ha un
/// file oppure un link. Permesso `person.write`.
#[utoipa::path(put, path = "/documents/{document}", tag = "persons", params(("document" = Uuid, Path)),
    request_body = DocumentUpdate, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`document.link_invalid`, `document.file_or_link`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<DocumentUpdate>,
) -> laravel::Result<NoContent> {
    let mut document = Document::find_or_fail(id).await?;
    current
        .authorize(PersonDocumentPolicy::update, &document)
        .await?;
    // Senza health_data.read il link di un documento particolare arriva nullo: rimandarlo indietro
    // lo cancellerebbe, quindi si tiene quello salvato e cambia solo portal_hidden.
    let blind = !crate::permissions::has(current.id, crate::permissions::HEALTH_DATA_READ).await?
        && crate::actions::document_files::document(id).await?.special;
    let link = if blind {
        // un link nuovo da chi non vede i particolari non si ignora in silenzio: è un rifiuto
        if input
            .link_url
            .as_deref()
            .is_some_and(|l| !l.trim().is_empty())
        {
            current
                .require(crate::permissions::HEALTH_DATA_READ)
                .await?;
        }
        document.link_url.clone()
    } else {
        clean_link(input.link_url.as_deref())?
    };
    if link.is_some() && media::first(Collection::DocumentFile, id).await?.is_some() {
        return Err(AppError::FileOrLink.into());
    }
    update!(document {
        link_url: link,
        portal_hidden: input.portal_hidden,
    })
    .await?;
    Ok(NoContent)
}
