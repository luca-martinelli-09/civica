//! L'anteprima di un modello non ancora salvato: la pagina HTML dal vivo o il PDF come uscirà.

use crate::http::Valid;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::document_templates::{
    Draft, TemplateField, check, check_fields, context, file, given, sample_values,
};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::layouts::Layout;
use crate::models::PersonPolicy;
use crate::pdf;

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

/// Anteprima di un modello non ancora salvato, con dati d'esempio o di una persona: la pagina HTML
/// per l'anteprima dal vivo o il PDF come uscirà. Permesso `template.code`.
#[utoipa::path(post, path = "/document-templates/preview", tag = "documents", request_body = PreviewRequest,
    security(("session" = [])),
    responses((status = 200, description = "Pagina HTML o PDF", content_type = "application/octet-stream"),
              (status = 400, body = ErrorBody, description = "`template.invalid` (con `detail`)"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn store(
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
    crate::actions::document_templates::sample_engagement(code, &mut data);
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
