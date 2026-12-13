//! La personalizzazione di una notifica per email: il modello dell'ente nasce dal testo di sistema,
//! e da lì si modifica come gli altri modelli.

use laravel::http::NoContent;
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};

use crate::actions::emails::{EMAIL_LAYOUT, default_sources};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::email_notices::notice;
use crate::models::{DocumentTemplate, DocumentTemplatePolicy};

/// Fa il modello email di una notifica dal testo di sistema, nel template email di base: da lì si
/// modifica come gli altri modelli. Permesso `template.code`.
#[utoipa::path(post, path = "/email-notices/{code}/customization", tag = "documents", params(("code" = String, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Fatto (o c'era già)"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(code): Params<String>,
) -> laravel::Result<NoContent> {
    current.authorize(DocumentTemplatePolicy::code, ()).await?;
    crate::actions::document_templates::ensure_defaults().await?;
    if crate::actions::emails::WRITTEN_BY_SENDER.contains(&code.as_str()) {
        return Err(AppError::NotFound.into());
    }
    let (subject, html) =
        default_sources(&current.tenant.default_locale, &code).ok_or(AppError::NotFound)?;
    let info = notice(&current.tenant.default_locale, &code, None);
    let missing = !DocumentTemplate::query()
        .filter(DocumentTemplate::code.eq(&code))
        .exists()
        .await?;
    if missing {
        create!(DocumentTemplate {
            code: &code,
            kind: "email",
            version: 1,
            name: &info.name,
            subject,
            html,
            parent_code: EMAIL_LAYOUT,
            created_by_account_id: current.id,
            description: &info.description,
        })
        .await?;
    }
    Ok(NoContent)
}
