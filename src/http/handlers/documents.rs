//! Un documento registrato: la verifica della segreteria o la cancellazione di uno sbagliato.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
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
