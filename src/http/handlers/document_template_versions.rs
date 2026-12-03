//! Le versioni di un modello di documento: salvarlo ne pubblica una nuova, e le precedenti e i
//! documenti emessi non cambiano.

use crate::http::Valid;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};

use crate::actions::document_templates::{
    Draft, TemplateField, TemplateVersion, check, check_fields, ensure_defaults, given, insert,
    validate,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{DocumentTemplate, DocumentTemplatePolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NewVersion {
    pub name: String,
    #[serde(default)]
    pub paper: Option<String>,
    #[serde(default)]
    pub parent_code: Option<String>,
    /// L'oggetto, per i modelli email.
    #[serde(default)]
    pub subject: Option<String>,
    /// A cosa serve, in breve.
    #[serde(default)]
    pub description: Option<String>,
    pub html: String,
    #[serde(default)]
    pub guardian_signature_rule: Option<String>,
    #[serde(default)]
    pub fields: Vec<TemplateField>,
}

/// Pubblica una nuova versione del modello; le precedenti e i documenti emessi non cambiano.
/// Permesso `template.code`.
#[utoipa::path(post, path = "/document-templates/{code}/versions", tag = "documents",
    params(("code" = String, Path)), request_body = NewVersion, security(("session" = [])),
    responses((status = 201, body = TemplateVersion),
              (status = 400, body = ErrorBody, description = "`template.invalid` (con `detail`), `structure.name_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
// l'ultima versione si legge bloccata: due salvataggi insieme si mettono in fila
pub async fn store(
    current: CurrentAccount,
    Params(code): Params<String>,
    Valid(v): Valid<NewVersion>,
) -> laravel::Result<Created<TemplateVersion>> {
    current.authorize(DocumentTemplatePolicy::code, ()).await?;
    ensure_defaults().await?;
    // il lucchetto sulla riga più recente mette in fila due salvataggi contemporanei
    let DocumentTemplate {
        kind,
        version: last,
        ..
    } = DocumentTemplate::query()
        .filter(DocumentTemplate::code.eq(&code))
        .order_by(DocumentTemplate::version.desc())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let draft = Draft {
        name: &v.name,
        description: given(&v.description),
        subject: given(&v.subject),
        paper: given(&v.paper),
        parent: given(&v.parent_code),
        html: &v.html,
        rule: v.guardian_signature_rule.as_deref(),
        fields: &v.fields,
    };
    check(&kind, &draft)?;
    check_fields(&v.fields)?;
    validate(&current, &code, &kind, &draft).await?;
    let saved = insert(&current, &code, &kind, last + 1, &draft).await?;
    Ok(Created(saved))
}
