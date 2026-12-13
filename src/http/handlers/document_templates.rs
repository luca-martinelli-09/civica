//! Modelli di documento con versioni (analisi §20.4): l'elenco, un modello a una versione, il
//! nuovo modello e l'anteprima di uno non ancora salvato. Le regole dei modelli sono in
//! `actions::document_templates`.

use crate::http::Query;
use crate::http::Valid;
use axum::response::Response;
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::AppState;
use crate::actions::document_templates::{
    Draft, ISSUABLE, TemplateField, TemplateVersion, check, check_fields, context, ensure_defaults,
    file, given, insert, sample_values, template_version, validate,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::layouts::Layout;
use crate::models::{DocumentTemplate, DocumentTemplatePolicy, PersonPolicy};
use crate::pdf;
use crate::permissions::TEMPLATE_CODE;
use crate::sql::Fetch as _;
use crate::support::time::to_utc;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TemplateSummary {
    pub id: Uuid,
    pub code: String,
    /// `receipt`, `membership_card`, `ticket`, `letter`.
    pub kind: String,
    pub name: String,
    /// `a4`, `a6`, `cr80` (tessera); assente = dal template che estende.
    pub paper: Option<String>,
    /// Il template (`kind = layout`) che estende.
    pub parent_code: Option<String>,
    /// L'oggetto, per i modelli email.
    pub subject: Option<String>,
    /// A cosa serve.
    pub description: Option<String>,
    /// Versione in uso, la più recente.
    pub version: i32,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    /// Si può emettere a una persona dalla sua scheda.
    pub issuable: bool,
    /// Campi da scrivere all'emissione.
    #[schema(value_type = Vec<TemplateField>)]
    pub fields: Value,
}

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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PreviewRequest {
    pub kind: String,
    /// Il codice, se è un modello o template già salvato (per riconoscere un giro di estensioni).
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub paper: Option<String>,
    #[serde(default)]
    pub parent_code: Option<String>,
    /// L'oggetto, per i modelli email.
    #[serde(default)]
    pub subject: Option<String>,
    pub html: String,
    /// Persona vera per i dati; senza, una persona d'esempio.
    pub person_id: Option<Uuid>,
    /// `html` (veloce, per l'anteprima dal vivo) o `pdf` (come uscirà).
    pub format: String,
    /// Campi da scrivere all'emissione: nell'anteprima con valori d'esempio.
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
    // SQL: `distinct on` per l'ultima versione di ogni modello
    let rows = crate::sql::query(
        "select distinct on (code) id, code, kind, name, paper, parent_code, subject, description, version, created_at, kind = any($1) as issuable, fields
         from document_template order by code, version desc",
    )
    .bind(ISSUABLE).all()
    .await?;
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

/// Anteprima di un modello non ancora salvato, con dati d'esempio o di una persona: la pagina HTML
/// per l'anteprima dal vivo o il PDF come uscirà. Permesso `template.code`.
#[utoipa::path(post, path = "/document-templates/preview", tag = "documents", request_body = PreviewRequest,
    security(("session" = [])),
    responses((status = 200, description = "Pagina HTML o PDF", content_type = "application/octet-stream"),
              (status = 400, body = ErrorBody, description = "`template.invalid` (con `detail`)"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn preview(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(p): Valid<PreviewRequest>,
) -> laravel::Result<Response> {
    let draft = Draft {
        name: "anteprima",
        description: None,
        subject: given(&p.subject),
        paper: given(&p.paper),
        parent: given(&p.parent_code),
        html: &p.html,
        rule: None,
        fields: &p.fields,
    };
    if p.kind.starts_with("email") {
        crate::actions::template_texts::require_edit(&current).await?;
        let code = p.code.as_deref().unwrap_or_default();
        let html = crate::actions::emails::preview(
            &current,
            &p.kind,
            code,
            draft.subject,
            &p.html,
            draft.parent,
        )
        .await?;
        return Ok(file(html.into_bytes(), "text/html; charset=utf-8", None)?);
    }
    // i campi di un template si controllano al salvataggio: l'anteprima mostra comunque la pagina
    check(
        if p.kind == "layout" {
            "letter"
        } else {
            &p.kind
        },
        &draft,
    )?;
    crate::actions::template_texts::require_edit(&current).await?;
    if p.person_id.is_some() {
        current.authorize(PersonPolicy::view_any, ()).await?;
    }
    check_fields(&p.fields)?;
    let mut data = context(&current, &p.kind, p.person_id, "ANTEPRIMA").await?;
    data["fields"] = sample_values(&p.fields, data["today"].as_str().unwrap_or_default());
    let code = p.code.as_deref().unwrap_or_default();
    let page_src = Layout {
        code,
        html: &p.html,
        paper: draft.paper,
        parent: draft.parent,
    };
    // un template si vede con un testo d'esempio al posto del contenuto
    let sample = (p.kind == "layout").then(|| crate::layouts::SAMPLE_CONTENT.to_owned());
    let (html, format) = crate::layouts::compose_with(page_src, &data, None, sample).await?;
    if p.format == "pdf" {
        let bytes = pdf::render(state.pdf_service.as_deref(), html, format, false).await?;
        Ok(file(bytes, "application/pdf", None)?)
    } else {
        Ok(file(html.into_bytes(), "text/html; charset=utf-8", None)?)
    }
}
