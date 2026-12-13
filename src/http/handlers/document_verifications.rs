//! La verifica di un documento registrato da parte della segreteria.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{DocumentStatus, PersonDocument as Document, PersonDocumentPolicy};

/// Segna un documento come verificato dalla segreteria. Permesso `person.write`.
#[utoipa::path(post, path = "/documents/{document}/verification", tag = "persons", params(("document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Verificato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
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
