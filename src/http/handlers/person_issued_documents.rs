//! I documenti emessi a una persona dai modelli (lettere, attestati): l'elenco con le firme dei
//! tutori, l'emissione e l'anteprima prima di emettere.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::data::person_issued_documents::IssuedDocument;
use crate::actions::document_templates::{
    ISSUABLE, ensure_defaults, field_values, parse_fields, store as issue_document,
};
use crate::actions::signatures;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{DocumentTemplate, PersonPolicy};
use crate::permissions::PERSON_WRITE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct IssueRequest {
    /// Codice del modello; si usa la sua versione più recente.
    pub code: String,
    /// I valori dei campi del modello, per chiave.
    #[serde(default)]
    pub values: std::collections::HashMap<String, String>,
}

/// Documenti emessi a una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/issued-documents", tag = "documents", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<IssuedDocument>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<IssuedDocument>>> {
    let person = person.id;
    current.authorize(PersonPolicy::view_any, ()).await?;
    let rows = crate::actions::data::person_issued_documents::list(person).await?;
    let mut rows: Vec<IssuedDocument> = rows;
    for d in &mut rows {
        d.signatures =
            signatures::of_subject("issued_document", d.id, person, d.signature_rule.take())
                .await?;
    }
    Ok(Json(rows))
}

/// Emette a una persona un documento dalla versione in uso del modello: i dati si fissano adesso.
/// Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/issued-documents", tag = "documents", params(("person" = Uuid, Path)),
    request_body = IssueRequest, security(("session" = [])),
    responses((status = 201, body = IssuedDocument),
              (status = 400, body = ErrorBody, description = "`template.not_issuable`, `template.no_enrollment` (attestato senza iscrizione in corso), `template.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(r): Valid<IssueRequest>,
) -> laravel::Result<Created<IssuedDocument>> {
    current.require(PERSON_WRITE).await?;
    ensure_defaults().await?;
    let DocumentTemplate {
        kind, fields, html, ..
    } = crate::layouts::latest(&r.code).await?;
    if !ISSUABLE.contains(&kind.as_str()) {
        return Err(AppError::TemplateNotIssuable.into());
    }
    let campi = field_values(&parse_fields(fields), &r.values)?;
    let mut extra = json!({ "fields": campi });
    if let (Some(Value::Object(real)), Value::Object(target)) = (
        crate::actions::document_templates::certificate_data(&kind, &html, person).await?,
        &mut extra,
    ) {
        target.extend(real);
    }
    let id = issue_document(&current, &r.code, person, Some(extra), None).await?;
    let doc = crate::actions::data::person_issued_documents::find(id).await?;
    Ok(Created(doc))
}
