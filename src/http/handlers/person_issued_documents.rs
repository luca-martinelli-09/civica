//! I documenti emessi a una persona dai modelli (lettere, attestati): l'elenco con le firme dei
//! tutori, l'emissione e l'anteprima prima di emettere.

use crate::http::Valid;
use axum::response::Response;
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::document_templates::{
    ISSUABLE, MAX_VALUE, context, ensure_defaults, field_values, file, parse_fields, sample_values,
    store as issue_document,
};
use crate::actions::signatures;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::layouts::{Layout, compose};
use crate::models::{self, DocumentTemplate, PersonPolicy};
use crate::permissions::PERSON_WRITE;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct IssuedDocument {
    pub id: Uuid,
    pub template_name: String,
    pub template_version: i32,
    pub verification_code: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub issued_at: DateTime<Utc>,
    #[serde(skip)]
    pub person_id: Option<Uuid>,
    /// Regola delle firme, se il modello la chiede e la persona è minorenne.
    #[serde(skip)]
    pub signature_rule: Option<String>,
    #[sqlx(skip)]
    pub signatures: signatures::DocumentSignatures,
}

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

const ISSUED_COLUMNS: &str = "d.id, t.name as template_name, t.version as template_version, d.verification_code, d.issued_at,
    d.person_id, case when (select p.birth_date from person p where p.tenant_id = d.tenant_id and p.id = d.person_id)
                           > (now() at time zone 'Europe/Rome')::date - interval '18 years' then t.guardian_signature_rule end as signature_rule";

/// Documenti emessi a una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/issued-documents", tag = "documents", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<IssuedDocument>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<IssuedDocument>>> {
    let person = person.id;
    current.authorize(PersonPolicy::view_any, ()).await?;
    // SQL: join col modello, firme dei tutori solo per i minorenni (età dal database)
    let rows = crate::sql::query_built(&format!(
        "select {ISSUED_COLUMNS} from issued_document d
         join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id
         where d.person_id = $1 order by d.issued_at desc"
    ))
    .bind(person)
    .all()
    .await?;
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
              (status = 400, body = ErrorBody, description = "`template.not_issuable`, `template.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(r): Valid<IssueRequest>,
) -> laravel::Result<Created<IssuedDocument>> {
    current.require(PERSON_WRITE).await?;
    ensure_defaults().await?;
    let DocumentTemplate { kind, fields, .. } = crate::layouts::latest(&r.code).await?;
    if !ISSUABLE.contains(&kind.as_str()) {
        return Err(AppError::TemplateNotIssuable.into());
    }
    let campi = field_values(&parse_fields(fields), &r.values)?;
    let id = issue_document(
        &current,
        &r.code,
        person,
        Some(json!({ "fields": campi })),
        None,
    )
    .await?;
    // SQL: come sopra
    let doc = crate::sql::query_built(&format!(
        "select {ISSUED_COLUMNS} from issued_document d
         join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id where d.id = $1"
    ))
    .bind(id).one()
    .await?;
    Ok(Created(doc))
}

/// Anteprima di un documento prima di emetterlo: la versione in uso del modello con i dati della
/// persona e i valori scritti fin qui; un campo ancora vuoto mostra la sua etichetta tra parentesi.
/// Pagina HTML, non salva niente. Permesso `person.read`.
#[utoipa::path(post, path = "/persons/{person}/issued-documents/preview", tag = "documents", params(("person" = Uuid, Path)),
    request_body = IssueRequest, security(("session" = [])),
    responses((status = 200, description = "Pagina HTML", content_type = "text/html"),
              (status = 400, body = ErrorBody, description = "`template.not_issuable`, `template.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn preview(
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
