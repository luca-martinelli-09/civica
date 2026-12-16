//! Modelli di documento con versioni (analisi §20.4): l'elenco, un modello a una versione, il
//! nuovo modello e l'anteprima di uno non ancora salvato. Le regole dei modelli sono in
//! `actions::document_templates`.

use crate::actions::removals;
use crate::http::Query;
use crate::http::Valid;
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;

use crate::actions::document_templates::{
    Draft, TemplateField, TemplateVersion, check, check_fields, ensure_defaults, given, insert,
    is_default, template_version, validate,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{DocumentTemplate, DocumentTemplatePolicy};
use crate::permissions::TEMPLATE_CODE;
use crate::support::time::to_utc;

pub use crate::actions::data::document_templates::TemplateSummary;

#[derive(Serialize, utoipa::ToSchema)]
pub struct VersionInfo {
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub issued: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TemplateDetail {
    pub template: TemplateVersion,
    /// Tutte le versioni, dalla più recente.
    pub versions: Vec<VersionInfo>,
    /// Chi accede può modificare il codice (`template.code`), non solo i testi.
    pub can_code: bool,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct VersionQuery {
    /// Versione da leggere; senza, la più recente.
    #[param(nullable)]
    pub version: Option<i32>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NewTemplate {
    pub code: String,
    /// `layout` per un template, altrimenti il tipo del modello.
    pub kind: String,
    pub name: String,
    /// Assente = dal template che estende.
    #[serde(default)]
    pub paper: Option<String>,
    /// Il template che estende.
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

/// Modelli dell'ente, ciascuno alla versione in uso. Permesso `person.read`.
#[utoipa::path(get, path = "/document-templates", tag = "documents", security(("session" = [])),
    responses((status = 200, body = Vec<TemplateSummary>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TemplateSummary>>> {
    current
        .authorize(DocumentTemplatePolicy::view_any, ())
        .await?;
    let rows = crate::actions::data::document_templates::latest().await?;
    Ok(Json(rows))
}

/// Nuovo modello, alla versione 1. Permesso `template.code`.
#[utoipa::path(post, path = "/document-templates", tag = "documents", request_body = NewTemplate,
    security(("session" = [])),
    responses((status = 201, body = TemplateVersion),
              (status = 400, body = ErrorBody, description = "`template.invalid` (con `detail`), `structure.code_invalid`, `structure.name_required`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<NewTemplate>,
) -> laravel::Result<Created<TemplateVersion>> {
    let code = t.code.trim().to_lowercase();
    if code.is_empty()
        || !code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(AppError::CodeInvalid.into());
    }
    let draft = Draft {
        name: &t.name,
        description: given(&t.description),
        subject: given(&t.subject),
        paper: given(&t.paper),
        parent: given(&t.parent_code),
        html: &t.html,
        rule: t.guardian_signature_rule.as_deref(),
        fields: &t.fields,
    };
    check(&t.kind, &draft)?;
    check_fields(&t.fields)?;
    current.authorize(DocumentTemplatePolicy::code, ()).await?;
    validate(&current, &code, &t.kind, &draft).await?;
    let taken = DocumentTemplate::query()
        .filter(DocumentTemplate::code.eq(&code))
        .exists()
        .await?;
    if taken {
        return Err(AppError::CodeTaken.into());
    }
    let saved = insert(&current, &code, &t.kind, 1, &draft).await?;
    // un modello con la vecchia carta intestata fissa passa subito al template
    ensure_defaults().await?;
    Ok(Created(saved))
}

/// Un modello a una versione (la più recente se non indicata), con l'elenco delle versioni.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/document-templates/{code}", tag = "documents",
    params(("code" = String, Path), VersionQuery), security(("session" = [])),
    responses((status = 200, body = TemplateDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    Params(code): Params<String>,
    Query(q): Query<VersionQuery>,
) -> laravel::Result<Json<TemplateDetail>> {
    current
        .authorize(DocumentTemplatePolicy::view_any, ())
        .await?;
    let versions = DocumentTemplate::query()
        .filter(DocumentTemplate::code.eq(&code))
        .with_count(DocumentTemplate::issued)
        .order_by(DocumentTemplate::version.desc())
        .get()
        .await?;
    let template = versions
        .iter()
        .find(|t| q.version.is_none_or(|v| t.version == v))
        .map(|t| template_version(t.clone(), t.issued.count()))
        .ok_or(AppError::NotFound)?;
    let versions = versions
        .into_iter()
        .map(|t| VersionInfo {
            version: t.version,
            created_at: to_utc(t.created_at),
            issued: t.issued.count().cast_signed(),
        })
        .collect();
    let can_code = crate::permissions::has(current.id, TEMPLATE_CODE).await?;
    Ok(Json(TemplateDetail {
        template,
        versions,
        can_code,
    }))
}

/// Elimina un modello con le sue versioni, se non ha emesso documenti; una notifica per email torna
/// al testo di sistema. I modelli di partenza restano. Permesso `template.code`.
#[utoipa::path(delete, path = "/document-templates/{code}", tag = "documents", params(("code" = String, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`document_template.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(code): Params<String>,
) -> laravel::Result<NoContent> {
    current.authorize(DocumentTemplatePolicy::code, ()).await?;
    let extended = DocumentTemplate::query()
        .filter(DocumentTemplate::parent_code.eq(&code))
        .exists()
        .await?;
    removals::refuse_if(is_default(&code) || extended, "document_template.in_use")?;
    let done = crate::actions::data::document_templates::delete(&code)
        .await
        .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
            true => AppError::InUse("document_template.in_use"),
            false => e.into(),
        })?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
