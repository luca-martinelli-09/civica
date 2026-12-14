//! L'anteprima di un documento da emettere a una persona: pagina HTML, non salva niente.

use crate::http::Valid;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::document_templates::{
    ISSUABLE, MAX_VALUE, context, ensure_defaults, file, parse_fields, sample_values,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::person_issued_documents::IssueRequest;
use crate::layouts::{Layout, compose};
use crate::models::{self, DocumentTemplate, PersonPolicy};

/// Anteprima di un documento prima di emetterlo: la versione in uso del modello con i dati della
/// persona e i valori scritti fin qui; un campo ancora vuoto mostra la sua etichetta tra parentesi.
/// Pagina HTML, non salva niente. Permesso `person.read`.
#[utoipa::path(post, path = "/persons/{person}/issued-documents/preview", tag = "documents", params(("person" = Uuid, Path)),
    request_body = IssueRequest, security(("session" = [])),
    responses((status = 200, description = "Pagina HTML", content_type = "text/html"),
              (status = 400, body = ErrorBody, description = "`template.not_issuable`, `template.no_enrollment` (attestato senza iscrizione in corso), `template.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(r): Valid<IssueRequest>,
) -> laravel::Result<Response> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    ensure_defaults().await?;
    let DocumentTemplate {
        kind,
        html,
        fields,
        paper: own_paper,
        parent_code: parent,
        ..
    } = crate::layouts::latest(&r.code).await?;
    if !ISSUABLE.contains(&kind.as_str()) {
        return Err(AppError::TemplateNotIssuable.into());
    }
    // la persona deve esserci (e il ruolo vederla): il contesto da solo non lo controlla
    models::Person::find(person)
        .await?
        .ok_or(AppError::NotFound)?;
    let fields = parse_fields(fields);
    let mut data = context(&current, &kind, Some(person), "ANTEPRIMA").await?;
    if let (Some(Value::Object(real)), Some(target)) = (
        crate::actions::document_templates::certificate_data(&kind, &html, person).await?,
        data.as_object_mut(),
    ) {
        target.extend(real);
    }
    let mut campi = sample_values(&fields, data["today"].as_str().unwrap_or_default());
    for f in &fields {
        if let Some(v) = r
            .values
            .get(&f.key)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
        {
            campi[&f.key] = Value::String(v.chars().take(MAX_VALUE).collect());
        }
    }
    data["fields"] = campi;
    let source = Layout {
        code: &r.code,
        html: &html,
        paper: own_paper.as_deref(),
        parent: parent.as_deref(),
    };
    let (page, _) = compose(source, &data, None).await?;
    Ok(file(page.into_bytes(), "text/html; charset=utf-8", None)?)
}
