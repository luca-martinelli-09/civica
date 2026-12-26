//! La verifica di un documento registrato da parte della segreteria.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{DocumentStatus, PersonDocument as Document, PersonDocumentPolicy};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SeenFile {
    /// Il file guardato (`file_id` dell'elenco): se intanto è cambiato il documento non si verifica.
    pub file: Option<Uuid>,
}

/// Segna un documento come verificato dalla segreteria. Permesso `person.write`.
#[utoipa::path(post, path = "/documents/{document}/verification", tag = "persons", params(("document" = Uuid, Path), SeenFile),
    security(("session" = [])),
    responses((status = 204, description = "Verificato"), (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`document.file_changed`: il file non è più quello guardato")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    crate::http::Query(q): crate::http::Query<SeenFile>,
) -> laravel::Result<NoContent> {
    let mut document = Document::query()
        .filter(Document::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(crate::error::AppError::NotFound)?;
    current
        .authorize(PersonDocumentPolicy::decide, &document)
        .await?;
    let file = crate::actions::media::first(crate::actions::media::Collection::DocumentFile, id)
        .await?
        .map(|m| m.id);
    if q.file.is_some() && q.file != file {
        return Err(crate::error::AppError::InUse("document.file_changed").into());
    }
    update!(document {
        status: DocumentStatus::Verified,
        verified_by_account_id: current.id,
        verified_at: laravel::now().timestamp(),
        rejection_reason: None::<String>,
    })
    .await?;
    Ok(NoContent)
}
