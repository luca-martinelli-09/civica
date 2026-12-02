//! Modelli di documento con versioni (analisi §20.4): ricevuta, tessera, biglietto e lettera in
//! HTML con il motore ristretto di `templates`. Salvare un modello ne pubblica una nuova versione;
//! un documento emesso conserva la versione e i dati con cui è nato, e il suo PDF si rifà identico.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::branding;
use crate::error::{AppError, ErrorBody};
use crate::layouts::{Layout, compose};
use crate::pdf::{self, Paper};
use crate::permissions::{PERSON_READ, PERSON_WRITE, TEMPLATE_CODE};
use crate::signatures;
use crate::templates;

/// Modelli predefiniti: ogni ente li trova alla versione 1 e li modifica da lì.
const DEFAULTS: [(&str, &str, &str, &str, &str); 8] = [
    (
        "ricevuta",
        "receipt",
        "Ricevuta",
        "a4",
        include_str!("../templates/receipt.html"),
    ),
    (
        "tessera",
        "membership_card",
        "Tessera",
        "cr80",
        include_str!("../templates/membership_card.html"),
    ),
    (
        "biglietto",
        "ticket",
        "Biglietto",
        "a6",
        include_str!("../templates/ticket.html"),
    ),
    (
        "lettera",
        "letter",
        "Lettera",
        "a4",
        include_str!("../templates/letter.html"),
    ),
    (
        "riepilogo-730",
        "tax_summary",
        "Riepilogo per il 730",
        "a4",
        include_str!("../templates/tax_summary.html"),
    ),
    (
        "verbale-consegna",
        "loan",
        "Verbale di consegna",
        "a4",
        include_str!("../templates/loan.html"),
    ),
    (
        "lettera-incarico",
        "letter",
        "Lettera d'incarico",
        "a4",
        include_str!("../templates/engagement_letter.html"),
    ),
    (
        "attestato-frequenza",
        "certificate",
        "Attestato di frequenza",
        "a4",
        include_str!("../templates/certificate.html"),
    ),
];

const KINDS: [&str; 10] = [
    "layout",
    "email_layout",
    "email",
    "receipt",
    "membership_card",
    "ticket",
    "letter",
    "loan",
    "certificate",
    "tax_summary",
];
const PAPERS: [&str; 3] = ["a4", "a6", "cr80"];
/// Ricevute, tessere, biglietti e verbali di consegna si emettono dalle loro funzioni (F4, F5, F8, F9).
const ISSUABLE: [&str; 2] = ["letter", "certificate"];
const FIELD_KINDS: [&str; 4] = ["text", "long_text", "date", "number"];
const MAX_FIELDS: usize = 30;
const MAX_VALUE: usize = 4000;

/// Un dato da scrivere quando si emette il documento: nel testo è `{{ fields.<key> }}`.
#[derive(Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TemplateField {
    pub key: String,
    pub label: String,
    /// `text`, `long_text`, `date` (AAAA-MM-GG, nel testo con `| date`), `number`.
    pub kind: String,
    #[serde(default)]
    pub required: bool,
}

pub(crate) fn check_fields(fields: &[TemplateField]) -> Result<(), AppError> {
    if fields.len() > MAX_FIELDS {
        return Err(AppError::TemplateInvalid(format!(
            "al massimo {MAX_FIELDS} campi"
        )));
    }
    for (i, f) in fields.iter().enumerate() {
        let key_ok = f.key.len() <= 40
            && f.key.starts_with(|c: char| c.is_ascii_lowercase())
            && f.key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !key_ok || f.label.trim().is_empty() || !FIELD_KINDS.contains(&f.kind.as_str()) {
            return Err(AppError::TemplateInvalid(format!(
                "campo non valido: {}",
                f.key
            )));
        }
        if fields[..i].iter().any(|g| g.key == f.key) {
            return Err(AppError::TemplateInvalid(format!(
                "campo ripetuto: {}",
                f.key
            )));
        }
    }
    Ok(())
}

/// Valori d'esempio dei campi, per l'anteprima e la prova del modello.
fn sample_values(fields: &[TemplateField], today: &str) -> Value {
    Value::Object(
        fields
            .iter()
            .map(|f| {
                let v = match f.kind.as_str() {
                    "date" => today.to_owned(),
                    "number" => "1".to_owned(),
                    _ => format!("[{}]", f.label.trim()),
                };
                (f.key.clone(), Value::String(v))
            })
            .collect(),
    )
}

/// I valori scritti all'emissione, controllati sui campi del modello.
fn field_values(
    fields: &[TemplateField],
    given: &std::collections::HashMap<String, String>,
) -> Result<Value, AppError> {
    if let Some(k) = given.keys().find(|k| !fields.iter().any(|f| &f.key == *k)) {
        return Err(AppError::TemplateValuesInvalid(format!(
            "campo sconosciuto: {k}"
        )));
    }
    let mut out = serde_json::Map::new();
    for f in fields {
        let v = given.get(&f.key).map(|v| v.trim()).unwrap_or_default();
        if v.is_empty() {
            if f.required {
                return Err(AppError::TemplateValuesInvalid(format!(
                    "manca «{}»",
                    f.label.trim()
                )));
            }
            continue;
        }
        let ok = v.len() <= MAX_VALUE
            && match f.kind.as_str() {
                "date" => chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").is_ok(),
                "number" => v.replace(',', ".").parse::<f64>().is_ok(),
                _ => true,
            };
        if !ok {
            return Err(AppError::TemplateValuesInvalid(format!(
                "«{}» non valido",
                f.label.trim()
            )));
        }
        out.insert(f.key.clone(), Value::String(v.to_owned()));
    }
    Ok(Value::Object(out))
}

fn parse_fields(v: Value) -> Vec<TemplateField> {
    serde_json::from_value(v).unwrap_or_default()
}
const MAX_HTML: usize = 200_000;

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
    pub created_at: DateTime<Utc>,
    /// Si può emettere a una persona dalla sua scheda.
    pub issuable: bool,
    /// Campi da scrivere all'emissione.
    #[schema(value_type = Vec<TemplateField>)]
    pub fields: Value,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TemplateVersion {
    pub id: Uuid,
    pub code: String,
    pub kind: String,
    pub name: String,
    pub paper: Option<String>,
    pub parent_code: Option<String>,
    pub subject: Option<String>,
    pub description: Option<String>,
    pub version: i32,
    pub html: String,
    pub created_at: DateTime<Utc>,
    /// Documenti emessi con questa versione.
    pub issued: i64,
    /// Firme dei tutori quando il documento è emesso a un minore: `one`, `one_with_declaration`,
    /// `both`; assente = nessuna firma.
    pub guardian_signature_rule: Option<String>,
    /// Campi da scrivere all'emissione.
    #[schema(value_type = Vec<TemplateField>)]
    pub fields: Value,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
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

#[derive(Deserialize, utoipa::IntoParams)]
pub struct VersionQuery {
    /// Versione da leggere; senza, la più recente.
    pub version: Option<i32>,
}

#[derive(Deserialize, utoipa::ToSchema)]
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

#[derive(Deserialize, utoipa::ToSchema)]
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

#[derive(Deserialize, utoipa::ToSchema)]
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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct IssuedDocument {
    pub id: Uuid,
    pub template_name: String,
    pub template_version: i32,
    pub verification_code: String,
    pub issued_at: DateTime<Utc>,
    #[serde(skip)]
    pub person_id: Option<Uuid>,
    /// Regola delle firme, se il modello la chiede e la persona è minorenne.
    #[serde(skip)]
    pub signature_rule: Option<String>,
    #[sqlx(skip)]
    pub signatures: signatures::DocumentSignatures,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct IssueRequest {
    /// Codice del modello; si usa la sua versione più recente.
    pub code: String,
    /// I valori dei campi del modello, per chiave.
    #[serde(default)]
    pub values: std::collections::HashMap<String, String>,
}

pub(crate) fn paper(p: &str) -> Paper {
    match p {
        "a6" => Paper::A6,
        "cr80" => Paper::Card,
        _ => Paper::A4,
    }
}

const LETTERHEAD: &str = include_str!("../templates/letterhead.html");

/// I dati pronti per comporre, con i blocchi HTML fatti qui e non dal modello: il logo e le firme
/// dalla loro impronta, il QR di verifica, la vecchia carta intestata fissa delle versioni di prima
/// dei template.
pub(crate) struct Prepared {
    data: Value,
    blocks: Vec<(String, String)>,
}

pub(crate) async fn prepare(conn: &mut PgConnection, data: &Value) -> Result<Prepared, AppError> {
    let mut data = data.clone();
    // i documenti emessi prima tengono i valori in `campi`, e le loro versioni li leggono da lì
    if data.get("fields").is_none() && data.get("campi").is_some() {
        data["fields"] = data["campi"].clone();
    } else if data.get("campi").is_none() && data.get("fields").is_some() {
        data["campi"] = data["fields"].clone();
    }
    if let Some(sha) = data["org"]["logo_sha256"].as_str().map(str::to_owned) {
        data["org"]["logo"] = branding::logo_url(conn, &sha)
            .await?
            .map_or(Value::Null, Value::from);
    }
    let letterhead = templates::render(LETTERHEAD, &data).map_err(AppError::Internal)?;
    let mut blocks = vec![("letterhead".to_owned(), letterhead)];
    // le firme dall'impronta salvata nel documento: un documento emesso tiene quella che aveva
    for role in ["president", "secretary"] {
        let img = match data["org"][format!("{role}_signature_sha256")].as_str() {
            Some(sha) => branding::logo_url(conn, sha).await?.map(|url| {
                format!(r#"<img src="{url}" alt="" style="height: 48pt; width: auto;">"#)
            }),
            None => None,
        };
        blocks.push((format!("{role}_signature"), img.unwrap_or_default()));
    }
    // il QR di verifica è SVG generato qui, non testo del documento
    let qr = data["document"]["qr_svg"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    blocks.push(("verify_qr".to_owned(), qr));
    Ok(Prepared { data, blocks })
}

/// Una pagina con i dati; `content` è la pagina che estende questo template.
pub(crate) fn render_body(
    p: &Prepared,
    html: &str,
    content: Option<String>,
) -> Result<String, AppError> {
    let mut blocks: Vec<(&str, String)> = p
        .blocks
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    if let Some(c) = content {
        // `contenuto`: il nome di prima, per le versioni che lo usano ancora
        blocks.push(("contenuto", c.clone()));
        blocks.push(("content", c));
    }
    templates::render_with(html, &p.data, &blocks).map_err(AppError::TemplateInvalid)
}

pub(crate) fn wrap(body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"it\"><head><meta charset=\"utf-8\"></head><body>{body}</body></html>"
    )
}

pub(crate) async fn ensure_defaults(conn: &mut PgConnection) -> Result<(), AppError> {
    crate::layouts::ensure(conn).await?;
    for (code, kind, name, paper, html) in DEFAULTS {
        // tessere e biglietti sono pagine piccole tutte loro; gli altri stanno sulla carta intestata
        let parent =
            (!["membership_card", "ticket"].contains(&kind)).then_some(crate::layouts::LETTERHEAD);
        sqlx::query(
            "insert into document_template (code, kind, version, name, paper, html, parent_code)
             select $1, $2, 1, $3, $4, $5, $6
             where not exists (select 1 from document_template where code = $1)",
        )
        .bind(code)
        .bind(kind)
        .bind(name)
        .bind(paper)
        .bind(html)
        .bind(parent)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Dati d'esempio per i documenti che in emissione ricevono i dati dalla loro funzione.
fn sample(kind: &str) -> Value {
    match kind {
        "receipt" => json!({"receipt": {
            "number": "2026/0001", "date": crate::tenancy::today_offline().to_string(), "method": "bonifico",
            "items": [{"description": "Quota associativa 2026", "amount": 2500},
                      {"description": "Corso di nuoto, primo trimestre", "amount": 18000}],
            "total": 20500}}),
        "membership_card" => json!({"membership": {
            "number": "S-0042", "year": 2026, "category": "Ordinario", "valid_until": "2026-12-31"}}),
        "ticket" => json!({
            "event": {"title": "Concerto di Natale", "date": "2026-12-20", "time": "21:00", "place": "Teatro comunale",
                      "sponsors": ["Cassa Rurale", "Pro Loco"]},
            "ticket": {"code": "7KQ2M9XDA4F1", "type": "Intero", "seat": "Platea, fila C, posto 12", "price": 1000}}),
        "certificate" => json!({"enrollment": {
            "offer": "Corso di chitarra", "section": "Scuola di musica", "since": "2025-09-15",
            "status": "active"}, "purpose": "per la scuola"}),
        "tax_summary" => json!({"tax": {"year": 2025, "total": 45000, "rows": [{
            "beneficiary": "Giulia Bianchi", "beneficiary_tax_code": "BNCGLI14A41L781X",
            "rule_name": "Studio della musica dei ragazzi", "legal_ref": "art. 15, comma 1, lettera e-quater, TUIR",
            "receipts": "2025/0012, 2025/0031", "paid": 45000, "cap": 100000, "deductible": 45000}]}}),
        "loan" => json!({"loan": {
            "starts_on": crate::tenancy::today_offline().to_string(), "kind": "comodato gratuito",
            "asset": "Clarinetto in Si bemolle Yamaha YCL-255", "code": "STR-0001", "serial": "Y123456",
            "quantity": 1, "accessories": ["custodia", "bocchino"], "condition": "Buono",
            "due_on": "2027-06-30", "deposit": 5000}}),
        _ => json!({}),
    }
}

/// Dati di un documento: ente, persona (vera o d'esempio), data, codice di verifica.
async fn context(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    kind: &str,
    person: Option<Uuid>,
    verification_code: &str,
) -> Result<Value, AppError> {
    // shortcut: senza un'entità indicata emette la prima entità giuridica (lettere, anteprime)
    context_for(conn, &current.tenant, kind, person, None, verification_code).await
}

/// Come `context`, con l'entità che emette (le ricevute: quella dell'incasso).
pub(crate) async fn context_for(
    conn: &mut PgConnection,
    tenant: &crate::tenancy::Tenant,
    kind: &str,
    person: Option<Uuid>,
    entity: Option<Uuid>,
    verification_code: &str,
) -> Result<Value, AppError> {
    let org: Option<Value> = sqlx::query_scalar(
        "select jsonb_build_object('name', e.name, 'tax_code', e.tax_code, 'vat_number', e.vat_number,
                'address', e.address, 'logo_sha256', b.logo_sha256,
                'president_signature_sha256', b.president_signature_sha256,
                'secretary_signature_sha256', b.secretary_signature_sha256,
                'primary_color', coalesce(b.primary_color, '#1f1d1a'),
                'secondary_color', coalesce(b.secondary_color, '#6b655c'),
                'registrations', coalesce((
                    select jsonb_agg(jsonb_build_object('number', r.number, 'label',
                               case r.registry when 'runts' then 'RUNTS' when 'sport_registry' then 'RASD'
                                    when 'regional_music_schools' then 'Albo regionale scuole di musica'
                                    when 'pa_recognition' then 'Riconoscimento PA'
                                    else upper(r.registry) end) order by r.registry)
                    from legal_entity_registration r
                    where r.legal_entity_id = e.id and (r.until is null or r.until >= current_date)), '[]'))
         from legal_entity e
         left join branding b on b.tenant_id = e.tenant_id and b.legal_entity_id = e.id
         where $1::uuid is null or e.id = $1
         order by e.created_at limit 1",
    )
    .bind(entity)
    .fetch_optional(&mut *conn)
    .await?;
    let person = match person {
        Some(id) => sqlx::query_scalar::<_, Value>(
            "select jsonb_build_object('first_name', first_name, 'last_name', last_name,
                    'full_name', first_name || ' ' || last_name, 'tax_code', tax_code,
                    'birth_date', birth_date::text, 'street', street, 'postal_code', postal_code,
                    'city', city, 'province', province, 'email', email)
             from person where id = $1 and deleted_at is null",
        )
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?,
        None => json!({"first_name": "Giulia", "last_name": "Rossi", "full_name": "Giulia Rossi",
                       "tax_code": "RSSGLI12P45L781X", "birth_date": "2012-09-05", "street": "Via Roma 1",
                       "postal_code": "37060", "city": "Sona", "province": "VR", "email": null}),
    };
    let today = crate::tenancy::today(conn).await?;
    let mut data = json!({
        "org": org.unwrap_or_else(|| json!({"name": tenant.name, "primary_color": "#1f1d1a",
                                            "secondary_color": "#6b655c", "registrations": []})),
        "person": person,
        "today": today.to_string(),
        "document": {"verification_code": verification_code},
        "fields": {},
    });
    if let (Value::Object(base), Value::Object(extra)) = (&mut data, sample(kind)) {
        base.extend(extra);
    }
    Ok(data)
}

/// Una versione da salvare.
pub(crate) struct Draft<'a> {
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub subject: Option<&'a str>,
    pub paper: Option<&'a str>,
    pub parent: Option<&'a str>,
    pub html: &'a str,
    pub rule: Option<&'a str>,
    pub fields: &'a [TemplateField],
}

/// Un codice vuoto vale come assente.
fn given(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

pub(crate) fn check(kind: &str, d: &Draft) -> Result<(), AppError> {
    if d.rule
        .is_some_and(|r| !crate::signatures::RULES.contains(&r))
    {
        return Err(AppError::TemplateInvalid(format!(
            "regola delle firme non ammessa: {}",
            d.rule.unwrap_or_default()
        )));
    }
    if !KINDS.contains(&kind) || d.paper.is_some_and(|p| !PAPERS.contains(&p)) {
        return Err(AppError::TemplateInvalid(format!(
            "tipo o formato non ammesso: {kind}, {}",
            d.paper.unwrap_or_default()
        )));
    }
    let email = kind.starts_with("email");
    if email && d.paper.is_some() {
        return Err(AppError::TemplateInvalid(
            "le email non hanno formato".into(),
        ));
    }
    if !email && d.paper.is_none() && d.parent.is_none() {
        return Err(AppError::TemplateInvalid(
            "senza un template da estendere serve il formato".into(),
        ));
    }
    if (kind == "email") != d.subject.is_some_and(|s| !s.trim().is_empty()) {
        return Err(AppError::TemplateInvalid(
            "l'oggetto serve ai modelli email, e solo a loro".into(),
        ));
    }
    if email && (!d.fields.is_empty() || d.rule.is_some()) {
        return Err(AppError::TemplateInvalid(
            "campi e firme stanno nei documenti, non nelle email".into(),
        ));
    }
    if d.name.trim().is_empty() {
        return Err(AppError::NameRequired);
    }
    if d.html.len() > MAX_HTML {
        return Err(AppError::TemplateInvalid("modello troppo grande".into()));
    }
    if kind == "layout" || kind == "email_layout" {
        if !crate::template_texts::has_expr(d.html, "content") {
            return Err(AppError::TemplateInvalid(
                "un template ha bisogno di {{ content }}, dove va chi lo estende".into(),
            ));
        }
        if !d.fields.is_empty() || d.rule.is_some() {
            return Err(AppError::TemplateInvalid(
                "campi e firme stanno nei modelli, non nei template".into(),
            ));
        }
    }
    Ok(())
}

/// Pubblica la versione successiva trasformando l'HTML dell'ultima (editor visivo).
pub(crate) async fn republish(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    code: &str,
    fields: Option<Vec<TemplateField>>,
    change: impl FnOnce(&str) -> Result<String, AppError>,
) -> Result<TemplateVersion, AppError> {
    ensure_defaults(conn).await?;
    #[allow(clippy::type_complexity)]
    let (kind, last, name, paper, parent, subject, description, html, rule, old): (
        String,
        i32,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        Value,
    ) = sqlx::query_as(
        "select kind, version, name, paper, parent_code, subject, description, html, guardian_signature_rule, fields from document_template
             where code = $1 order by version desc limit 1 for update",
    )
    .bind(code)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let html = change(&html)?;
    let fields = fields.unwrap_or_else(|| parse_fields(old));
    let draft = Draft {
        name: &name,
        description: description.as_deref(),
        subject: subject.as_deref(),
        paper: paper.as_deref(),
        parent: parent.as_deref(),
        html: &html,
        rule: rule.as_deref(),
        fields: &fields,
    };
    check(&kind, &draft)?;
    check_fields(&fields)?;
    validate(conn, current, code, &kind, &draft).await?;
    insert(conn, current, code, &kind, last + 1, &draft).await
}

/// Un modello si salva solo se si compone con i dati d'esempio, campi compresi.
pub(crate) async fn validate(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    code: &str,
    kind: &str,
    d: &Draft<'_>,
) -> Result<(), AppError> {
    if let Some(parent) = d.parent {
        let family = if kind.starts_with("email") {
            "email_layout"
        } else {
            "layout"
        };
        let ok: bool = sqlx::query_scalar(
            "select exists (select 1 from document_template where code = $1 and kind = $2)",
        )
        .bind(parent)
        .bind(family)
        .fetch_one(&mut *conn)
        .await?;
        let builtin = parent == crate::layouts::LETTERHEAD && family == "layout"
            || parent == crate::emails::EMAIL_LAYOUT && family == "email_layout";
        if !ok && !builtin {
            return Err(AppError::TemplateInvalid(format!(
                "«{parent}» non è un template {}",
                if family == "layout" {
                    "dei documenti"
                } else {
                    "delle email"
                }
            )));
        }
    }
    if kind.starts_with("email") {
        return crate::emails::preview(conn, current, kind, code, d.subject, d.html, d.parent)
            .await
            .map(|_| ());
    }
    // i campi di legge possono stare anche nei template sopra (la carta intestata con il codice fiscale)
    let chain = crate::layouts::ancestors(conn, code, d.parent, None).await?;
    let whole = chain
        .iter()
        .fold(d.html.to_owned(), |all, (html, _)| all + html);
    if let Some(field) = crate::template_texts::missing_required(kind, &whole) {
        return Err(AppError::TemplateInvalid(format!(
            "manca il campo obbligatorio {{{{ {field} }}}}"
        )));
    }
    let mut data = context(conn, current, kind, None, "ESEMPIO").await?;
    data["fields"] = sample_values(d.fields, data["today"].as_str().unwrap_or_default());
    let page = Layout {
        code,
        html: d.html,
        paper: d.paper,
        parent: d.parent,
    };
    compose(conn, page, &data, None).await.map(|_| ())
}

fn file(
    bytes: Vec<u8>,
    mime: &'static str,
    disposition: Option<String>,
) -> Result<Response, AppError> {
    let mut res = bytes.into_response();
    res.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    if let Some(d) = disposition {
        res.headers_mut().insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_str(&d).map_err(|e| AppError::Internal(e.to_string()))?,
        );
    }
    Ok(res)
}

const VERSION_COLUMNS: &str =
    "t.id, t.code, t.kind, t.name, t.paper, t.parent_code, t.subject, t.description, t.version, t.html, t.created_at,
    (select count(*) from issued_document d where d.document_template_id = t.id) as issued,
    t.guardian_signature_rule, t.fields";

/// Modelli dell'ente, ciascuno alla versione in uso. Permesso `person.read`.
#[utoipa::path(get, path = "/document-templates", tag = "documents", security(("session" = [])),
    responses((status = 200, body = Vec<TemplateSummary>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<TemplateSummary>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    ensure_defaults(&mut tx).await?;
    let rows = sqlx::query_as(
        "select distinct on (code) id, code, kind, name, paper, parent_code, subject, description, version, created_at, kind = any($1) as issuable, fields
         from document_template order by code, version desc",
    )
    .bind(ISSUABLE)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Nuovo modello, alla versione 1. Permesso `template.code`.
#[utoipa::path(post, path = "/document-templates", tag = "documents", request_body = NewTemplate,
    security(("session" = [])),
    responses((status = 201, body = TemplateVersion),
              (status = 400, body = ErrorBody, description = "`template.invalid` (con `detail`), `structure.code_invalid`, `structure.name_required`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(t): Json<NewTemplate>,
) -> Result<(StatusCode, Json<TemplateVersion>), AppError> {
    let code = t.code.trim().to_lowercase();
    if code.is_empty()
        || !code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(AppError::CodeInvalid);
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
    let mut tx = current.begin(&state.pool).await?;
    check_fields(&t.fields)?;
    current.require(&mut tx, TEMPLATE_CODE).await?;
    ensure_defaults(&mut tx).await?;
    validate(&mut tx, &current, &code, &t.kind, &draft).await?;
    let taken: bool =
        sqlx::query_scalar("select exists (select 1 from document_template where code = $1)")
            .bind(&code)
            .fetch_one(&mut *tx)
            .await?;
    if taken {
        return Err(AppError::CodeTaken);
    }
    let saved = insert(&mut tx, &current, &code, &t.kind, 1, &draft).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

async fn insert(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    code: &str,
    kind: &str,
    version: i32,
    d: &Draft<'_>,
) -> Result<TemplateVersion, AppError> {
    let id: Uuid = sqlx::query_scalar(
        "insert into document_template (code, kind, version, name, paper, parent_code, html, created_by_account_id,
                                        guardian_signature_rule, fields, subject, description)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) returning id",
    )
    .bind(code)
    .bind(kind)
    .bind(version)
    .bind(d.name.trim())
    .bind(d.paper)
    .bind(d.parent)
    .bind(d.html)
    .bind(current.id)
    .bind(d.rule)
    .bind(serde_json::to_value(d.fields).map_err(|e| AppError::Internal(e.to_string()))?)
    .bind(d.subject.map(str::trim))
    .bind(d.description.map(str::trim))
    .fetch_one(&mut *conn)
    .await?;
    Ok(sqlx::query_as(&format!(
        "select {VERSION_COLUMNS} from document_template t where t.id = $1"
    ))
    .bind(id)
    .fetch_one(&mut *conn)
    .await?)
}

/// Un modello a una versione (la più recente se non indicata), con l'elenco delle versioni.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/document-templates/{code}", tag = "documents",
    params(("code" = String, Path), VersionQuery), security(("session" = [])),
    responses((status = 200, body = TemplateDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn detail(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(code): Path<String>,
    Query(q): Query<VersionQuery>,
) -> Result<Json<TemplateDetail>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    ensure_defaults(&mut tx).await?;
    let template: TemplateVersion = sqlx::query_as(&format!(
        "select {VERSION_COLUMNS} from document_template t
         where t.code = $1 and ($2::int is null or t.version = $2) order by t.version desc limit 1"
    ))
    .bind(&code)
    .bind(q.version)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let versions = sqlx::query_as(
        "select t.version, t.created_at,
                (select count(*) from issued_document d where d.document_template_id = t.id) as issued
         from document_template t where t.code = $1 order by t.version desc",
    )
    .bind(&code)
    .fetch_all(&mut *tx)
    .await?;
    let can_code = crate::permissions::has(&mut tx, current.id, TEMPLATE_CODE).await?;
    tx.commit().await?;
    Ok(Json(TemplateDetail {
        template,
        versions,
        can_code,
    }))
}

/// Pubblica una nuova versione del modello; le precedenti e i documenti emessi non cambiano.
/// Permesso `template.code`.
#[utoipa::path(post, path = "/document-templates/{code}/versions", tag = "documents",
    params(("code" = String, Path)), request_body = NewVersion, security(("session" = [])),
    responses((status = 201, body = TemplateVersion),
              (status = 400, body = ErrorBody, description = "`template.invalid` (con `detail`), `structure.name_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn new_version(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(code): Path<String>,
    Json(v): Json<NewVersion>,
) -> Result<(StatusCode, Json<TemplateVersion>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, TEMPLATE_CODE).await?;
    ensure_defaults(&mut tx).await?;
    // il lucchetto sulla riga più recente mette in fila due salvataggi contemporanei
    let (kind, last): (String, i32) = sqlx::query_as(
        "select kind, version from document_template where code = $1 order by version desc limit 1 for update",
    )
    .bind(&code)
    .fetch_optional(&mut *tx)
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
    validate(&mut tx, &current, &code, &kind, &draft).await?;
    let saved = insert(&mut tx, &current, &code, &kind, last + 1, &draft).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// Anteprima di un modello non ancora salvato, con dati d'esempio o di una persona: la pagina HTML
/// per l'anteprima dal vivo o il PDF come uscirà. Permesso `template.code`.
#[utoipa::path(post, path = "/document-templates/preview", tag = "documents", request_body = PreviewRequest,
    security(("session" = [])),
    responses((status = 200, description = "Pagina HTML o PDF", content_type = "application/octet-stream"),
              (status = 400, body = ErrorBody, description = "`template.invalid` (con `detail`)"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn preview(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(p): Json<PreviewRequest>,
) -> Result<Response, AppError> {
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
        let mut tx = current.begin(&state.pool).await?;
        crate::template_texts::require_edit(&mut tx, &current).await?;
        let code = p.code.as_deref().unwrap_or_default();
        let html = crate::emails::preview(
            &mut tx,
            &current,
            &p.kind,
            code,
            draft.subject,
            &p.html,
            draft.parent,
        )
        .await?;
        tx.commit().await?;
        return file(html.into_bytes(), "text/html; charset=utf-8", None);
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
    let mut tx = current.begin(&state.pool).await?;
    crate::template_texts::require_edit(&mut tx, &current).await?;
    if p.person_id.is_some() {
        current.require(&mut tx, PERSON_READ).await?;
    }
    check_fields(&p.fields)?;
    let mut data = context(&mut tx, &current, &p.kind, p.person_id, "ANTEPRIMA").await?;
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
    let (html, format) =
        crate::layouts::compose_with(&mut tx, page_src, &data, None, sample).await?;
    tx.commit().await?;
    if p.format == "pdf" {
        let bytes = pdf::render(state.pdf_service.as_deref(), html, format, false).await?;
        file(bytes, "application/pdf", None)
    } else {
        file(html.into_bytes(), "text/html; charset=utf-8", None)
    }
}

const ISSUED_COLUMNS: &str = "d.id, t.name as template_name, t.version as template_version, d.verification_code, d.issued_at,
    d.person_id, case when (select p.birth_date from person p where p.tenant_id = d.tenant_id and p.id = d.person_id)
                           > current_date - interval '18 years' then t.guardian_signature_rule end as signature_rule";

/// Documenti emessi a una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}/issued-documents", tag = "documents", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<IssuedDocument>)))]
pub async fn of_person(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<IssuedDocument>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "select {ISSUED_COLUMNS} from issued_document d
         join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id
         where d.person_id = $1 order by d.issued_at desc"
    ))
    .bind(person)
    .fetch_all(&mut *tx)
    .await?;
    let mut rows: Vec<IssuedDocument> = rows;
    for d in &mut rows {
        d.signatures =
            signatures::of_document(&mut tx, d.id, person, d.signature_rule.take()).await?;
    }
    tx.commit().await?;
    Ok(Json(rows))
}

/// Emette a una persona un documento dalla versione in uso del modello: i dati si fissano adesso.
/// Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{id}/issued-documents", tag = "documents", params(("id" = Uuid, Path)),
    request_body = IssueRequest, security(("session" = [])),
    responses((status = 201, body = IssuedDocument),
              (status = 400, body = ErrorBody, description = "`template.not_issuable`, `template.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn issue(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(r): Json<IssueRequest>,
) -> Result<(StatusCode, Json<IssuedDocument>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    ensure_defaults(&mut tx).await?;
    let (kind, fields): (String, Value) = sqlx::query_as(
        "select kind, fields from document_template where code = $1 order by version desc limit 1",
    )
    .bind(&r.code)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if !ISSUABLE.contains(&kind.as_str()) {
        return Err(AppError::TemplateNotIssuable);
    }
    let campi = field_values(&parse_fields(fields), &r.values)?;
    let id = store(
        &mut tx,
        &current,
        &r.code,
        person,
        Some(json!({ "fields": campi })),
        None,
    )
    .await?;
    let doc = sqlx::query_as(&format!(
        "select {ISSUED_COLUMNS} from issued_document d
         join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id where d.id = $1"
    ))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(doc)))
}

/// Anteprima di un documento prima di emetterlo: la versione in uso del modello con i dati della
/// persona e i valori scritti fin qui; un campo ancora vuoto mostra la sua etichetta tra parentesi.
/// Pagina HTML, non salva niente. Permesso `person.read`.
#[utoipa::path(post, path = "/persons/{id}/issued-documents/preview", tag = "documents", params(("id" = Uuid, Path)),
    request_body = IssueRequest, security(("session" = [])),
    responses((status = 200, description = "Pagina HTML", content_type = "text/html"),
              (status = 400, body = ErrorBody, description = "`template.not_issuable`, `template.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn issue_preview(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(r): Json<IssueRequest>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    ensure_defaults(&mut tx).await?;
    let (kind, html, fields, own_paper, parent): (String, String, Value, Option<String>, Option<String>) = sqlx::query_as(
        "select kind, html, fields, paper, parent_code from document_template where code = $1 order by version desc limit 1",
    )
    .bind(&r.code)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if !ISSUABLE.contains(&kind.as_str()) {
        return Err(AppError::TemplateNotIssuable);
    }
    // la persona deve esserci (e il ruolo vederla): il contesto da solo non lo controlla
    sqlx::query_scalar::<_, Uuid>("select id from person where id = $1")
        .bind(person)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let fields = parse_fields(fields);
    let mut data = context(&mut tx, &current, &kind, Some(person), "ANTEPRIMA").await?;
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
    let (page, _) = compose(&mut tx, source, &data, None).await?;
    tx.commit().await?;
    file(page.into_bytes(), "text/html; charset=utf-8", None)
}

/// PDF di un documento emesso, ricomposto dalla sua versione del modello e dai suoi dati.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/issued-documents/{id}/pdf", tag = "documents", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF (la segreteria, o la persona intestataria e la sua famiglia)", content_type = "application/pdf"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn pdf(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    // la segreteria, o la persona (e la sua famiglia) a cui il documento è intestato
    if !crate::permissions::has(&mut tx, current.id, PERSON_READ).await? {
        let family: Vec<Uuid> = crate::portal::family(&mut tx, current.person_id)
            .await?
            .into_iter()
            .map(|p| p.id)
            .collect();
        let ours: bool = sqlx::query_scalar(
            "select exists (select 1 from issued_document where id = $1 and person_id = any($2))",
        )
        .bind(id)
        .bind(&family)
        .fetch_one(&mut *tx)
        .await?;
        if !ours {
            return Err(AppError::NotFound);
        }
    }
    #[allow(clippy::type_complexity)]
    let (html, own_paper, parent, data, code, issued_at): (
        String,
        Option<String>,
        Option<String>,
        Value,
        String,
        DateTime<Utc>,
    ) = sqlx::query_as(
        "select t.html, t.paper, t.parent_code, d.data, t.code, d.issued_at from issued_document d
         join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id where d.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    // i template com'erano quando il documento è stato emesso
    let source = Layout {
        code: &code,
        html: &html,
        paper: own_paper.as_deref(),
        parent: parent.as_deref(),
    };
    let (page, format) = compose(&mut tx, source, &data, Some(issued_at)).await?;
    tx.commit().await?;
    let bytes = pdf::render(state.pdf_service.as_deref(), page, format, false).await?;
    let verification = data["document"]["verification_code"]
        .as_str()
        .unwrap_or_default();
    file(
        bytes,
        "application/pdf",
        Some(format!(
            "attachment; filename=\"{code}-{verification}.pdf\""
        )),
    )
}

/// Compone e salva un documento emesso per una persona dall'ultima versione del modello `code`;
/// `extra` aggiunge i dati di chi lo emette (es. l'incarico nella lettera d'incarico).
async fn store(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    code: &str,
    person: Uuid,
    extra: Option<Value>,
    origin: Option<&str>,
) -> Result<Uuid, AppError> {
    let (template_id, kind): (Uuid, String) = sqlx::query_as(
        "select id, kind from document_template where code = $1 order by version desc limit 1",
    )
    .bind(code)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let version = crate::layouts::latest(conn, code).await?;
    let verification = Uuid::new_v4().simple().to_string()[..12].to_uppercase();
    let mut data = context(conn, current, &kind, Some(person), &verification).await?;
    if let (Some(Value::Object(add)), Some(target)) = (extra, data.as_object_mut()) {
        target.extend(add);
    }
    if let Some(origin) = origin {
        crate::receipts::add_verification(&mut data, origin, &verification)?;
    }
    let source = Layout {
        code,
        html: &version.html,
        paper: version.paper.as_deref(),
        parent: version.parent_code.as_deref(),
    };
    compose(conn, source, &data, None).await?;
    Ok(sqlx::query_scalar(
        "insert into issued_document (document_template_id, person_id, data, verification_code, issued_by_account_id)
         values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(template_id)
    .bind(person)
    .bind(&data)
    .bind(&verification)
    .bind(current.id)
    .fetch_one(conn)
    .await?)
}

/// Come `issue_with`, con l'indirizzo e il QR della verifica pubblica (attestati).
pub(crate) async fn issue_verifiable(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    code: &str,
    person: Uuid,
    extra: Value,
    origin: &str,
) -> Result<Uuid, AppError> {
    ensure_defaults(conn).await?;
    store(conn, current, code, person, Some(extra), Some(origin)).await
}

/// Emette dal modello `code` (l'ultima versione) un documento per la persona con dati in più.
pub(crate) async fn issue_with(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    code: &str,
    person: Uuid,
    extra: Value,
) -> Result<Uuid, AppError> {
    ensure_defaults(conn).await?;
    store(conn, current, code, person, Some(extra), None).await
}
