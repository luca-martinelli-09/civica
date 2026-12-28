//! Modelli di documento con versioni (analisi §20.4): ricevuta, tessera, biglietto e lettera in
//! HTML con il motore ristretto di `templates`. Salvare un modello ne pubblica una nuova versione;
//! un documento emesso conserva la versione e i dati con cui è nato, e il suo PDF si rifà identico.

use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::db;
use laravel::model::{Relation as _, create};

use crate::actions::branding;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::layouts::{Layout, compose};
use crate::models::{self, DocumentTemplate};
use crate::pdf::Paper;
use crate::support::time::to_utc;
use crate::templates;

/// Modelli predefiniti: ogni ente li trova alla versione 1 e li modifica da lì.
const DEFAULTS: [(&str, &str, &str, &str, &str); 9] = [
    (
        "ricevuta",
        "receipt",
        "Ricevuta",
        "a4",
        include_str!("../../templates/receipt.html"),
    ),
    (
        "tessera",
        "membership_card",
        "Tessera",
        "cr80",
        include_str!("../../templates/membership_card.html"),
    ),
    (
        "biglietto",
        "ticket",
        "Biglietto",
        "a6",
        include_str!("../../templates/ticket.html"),
    ),
    (
        "lettera",
        "letter",
        "Lettera",
        "a4",
        include_str!("../../templates/letter.html"),
    ),
    (
        "riepilogo-iscrizione",
        "enrollment_summary",
        "Riepilogo dell'iscrizione",
        "a4",
        include_str!("../../templates/enrollment_summary.html"),
    ),
    (
        "riepilogo-730",
        "tax_summary",
        "Riepilogo per il 730",
        "a4",
        include_str!("../../templates/tax_summary.html"),
    ),
    (
        "verbale-consegna",
        "loan",
        "Verbale di consegna",
        "a4",
        include_str!("../../templates/loan.html"),
    ),
    (
        "lettera-incarico",
        "letter",
        "Lettera d'incarico",
        "a4",
        include_str!("../../templates/engagement_letter.html"),
    ),
    (
        "attestato-frequenza",
        "certificate",
        "Attestato di frequenza",
        "a4",
        include_str!("../../templates/certificate.html"),
    ),
];

const KINDS: [&str; 11] = [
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
    "enrollment_summary",
];
const PAPERS: [&str; 3] = ["a4", "a6", "cr80"];
/// Ricevute, tessere, biglietti e verbali di consegna si emettono dalle loro funzioni (F4, F5, F8, F9).
pub(crate) const ISSUABLE: [&str; 2] = ["letter", "certificate"];
const FIELD_KINDS: [&str; 4] = ["text", "long_text", "date", "number"];
const MAX_FIELDS: usize = 30;
pub(crate) const MAX_VALUE: usize = 4000;

/// Un dato da scrivere quando si emette il documento: nel testo è `{{ fields.<key> }}`.
#[laravel::input]
#[derive(Clone, Serialize, utoipa::ToSchema)]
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
pub(crate) fn sample_values(fields: &[TemplateField], today: &str) -> Value {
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
pub(crate) fn field_values(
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

pub(crate) fn parse_fields(v: Value) -> Vec<TemplateField> {
    serde_json::from_value(v).unwrap_or_default()
}
const MAX_HTML: usize = 200_000;

#[derive(Serialize, utoipa::ToSchema)]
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

pub(crate) fn paper(p: &str) -> Paper {
    match p {
        "a6" => Paper::A6,
        "cr80" => Paper::Card,
        _ => Paper::A4,
    }
}

const LETTERHEAD: &str = include_str!("../../templates/letterhead.html");

/// I dati pronti per comporre, con i blocchi HTML fatti qui e non dal modello: il logo e le firme
/// dalla loro impronta, il QR di verifica, la vecchia carta intestata fissa delle versioni di prima
/// dei template.
pub(crate) struct Prepared {
    data: Value,
    blocks: Vec<(String, String)>,
}

pub(crate) async fn prepare(data: &Value) -> Result<Prepared, AppError> {
    let mut data = data.clone();
    // i documenti emessi prima tengono i valori in `campi`, e le loro versioni li leggono da lì
    if data.get("fields").is_none() && data.get("campi").is_some() {
        data["fields"] = data["campi"].clone();
    } else if data.get("campi").is_none() && data.get("fields").is_some() {
        data["campi"] = data["fields"].clone();
    }
    if let Some(sha) = data["org"]["logo_sha256"].as_str().map(str::to_owned) {
        data["org"]["logo"] = branding::logo_url(&sha)
            .await?
            .map_or(Value::Null, Value::from);
    }
    let letterhead = templates::render(LETTERHEAD, &data).map_err(AppError::Internal)?;
    let mut blocks = vec![("letterhead".to_owned(), letterhead)];
    // le firme dall'impronta salvata nel documento: un documento emesso tiene quella che aveva
    for role in ["president", "secretary"] {
        let img = match data["org"][format!("{role}_signature_sha256")].as_str() {
            Some(sha) => branding::logo_url(sha).await?.map(|url| {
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

/// Uno dei modelli che ogni ente ha dall'inizio, e che `ensure_defaults` rimetterebbe.
pub(crate) fn is_default(code: &str) -> bool {
    code == crate::layouts::LETTERHEAD
        || code == crate::actions::emails::EMAIL_LAYOUT
        || DEFAULTS.iter().any(|(c, ..)| *c == code)
}

pub(crate) async fn ensure_defaults() -> Result<(), AppError> {
    crate::layouts::ensure().await?;
    let codes = DEFAULTS.map(|(code, ..)| code);
    let present = DocumentTemplate::query()
        .filter(DocumentTemplate::code.is_in(codes))
        .pluck(DocumentTemplate::code)
        .await?;
    for (code, kind, name, paper, html) in DEFAULTS {
        if present.iter().any(|p| p == code) {
            continue;
        }
        // tessere e biglietti sono pagine piccole tutte loro; gli altri stanno sulla carta intestata
        let parent =
            (!["membership_card", "ticket"].contains(&kind)).then_some(crate::layouts::LETTERHEAD);
        create!(DocumentTemplate {
            code,
            kind,
            version: 1,
            name,
            paper,
            html,
            parent_code: parent,
        })
        .await?;
    }
    Ok(())
}

/// I dati veri di un attestato emesso dalla scheda della persona, al posto di quelli d'esempio: la
/// sua iscrizione in corso più recente. Un modello che la stampa (`enrollment.`) senza iscrizione
/// non si emette.
pub(crate) async fn certificate_data(
    kind: &str,
    html: &str,
    person: Uuid,
) -> Result<Option<Value>, AppError> {
    if kind != "certificate" {
        return Ok(None);
    }
    let enrollment = crate::actions::data::document_requests::current_enrollment(person).await?;
    if enrollment.is_none() && html.contains("enrollment.") {
        return Err(AppError::TemplateNoEnrollment);
    }
    let enrollment = enrollment.map(|(offer, section, since)| {
        json!({"offer": offer, "section": section, "since": since.to_string()})
    });
    Ok(Some(json!({"enrollment": enrollment, "purpose": ""})))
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
        "enrollment_summary" => json!({"summary": {
            "person": "Giulia Bianchi", "offer": "Corso di chitarra 2026/27", "enrolled_on": "2026-09-15",
            "rows": [{"description": "Quota associativa", "due_date": "2026-09-30", "amount": 500, "paid": 500},
                     {"description": "Corso", "due_date": "2026-11-30", "amount": 27000, "paid": 0}],
            "total": 27500, "paid": 500, "due": 27000,
            "how": "Bonifico su IT60X0542811101000000123456, intestato all'associazione."}}),
        "loan" => json!({"loan": {
            "starts_on": crate::tenancy::today_offline().to_string(), "kind": "comodato gratuito",
            "asset": "Clarinetto in Si bemolle Yamaha YCL-255", "code": "STR-0001", "serial": "Y123456",
            "quantity": 1, "accessories": ["custodia", "bocchino"], "condition": "Buono",
            "due_on": "2027-06-30", "deposit": 5000}}),
        _ => json!({}),
    }
}

/// Dati di un documento: ente, persona (vera o d'esempio), data, codice di verifica.
pub(crate) async fn context(
    current: &CurrentAccount,
    kind: &str,
    person: Option<Uuid>,
    verification_code: &str,
) -> Result<Value, AppError> {
    // shortcut: senza un'entità indicata emette la prima entità giuridica (lettere, anteprime)
    context_for(&current.tenant, kind, person, None, verification_code).await
}

/// Come `context`, con l'entità che emette (le ricevute: quella dell'incasso).
pub(crate) async fn context_for(
    tenant: &crate::tenancy::Tenant,
    kind: &str,
    person: Option<Uuid>,
    entity: Option<Uuid>,
    verification_code: &str,
) -> Result<Value, AppError> {
    let entity = models::LegalEntity::query()
        .with(models::LegalEntity::branding)
        .with(models::LegalEntity::registrations.query(|r| {
            r.filter(db::raw!(
                "until is null or until >= (now() at time zone 'Europe/Rome')::date"
            ))
            .order_by(models::LegalEntityRegistration::registry)
        }))
        .when_some(entity, |q, id| q.filter(models::LegalEntity::id.eq(id)))
        .order_by(models::LegalEntity::created_at)
        .first()
        .await?;
    let color = crate::actions::site_theme::paper_color(tenant.id).await?;
    let org = entity.map(|e| {
        let b = e.branding.as_ref();
        let registrations: Vec<Value> = e
            .registrations
            .iter()
            .map(|r| {
                let label = match r.registry.as_str() {
                    "runts" => "RUNTS".to_owned(),
                    "sport_registry" => "RASD".to_owned(),
                    "regional_music_schools" => "Albo regionale scuole di musica".to_owned(),
                    "pa_recognition" => "Riconoscimento PA".to_owned(),
                    other => other.to_uppercase(),
                };
                json!({"number": r.number, "label": label})
            })
            .collect();
        json!({
            "name": e.name,
            "tax_code": e.tax_code,
            "vat_number": e.vat_number,
            "address": e.address,
            "logo_sha256": b.and_then(|b| b.logo_sha256.as_deref()),
            "president_signature_sha256": b.and_then(|b| b.president_signature_sha256.as_deref()),
            "secretary_signature_sha256": b.and_then(|b| b.secretary_signature_sha256.as_deref()),
            "primary_color": b.and_then(|b| b.own_color()).unwrap_or(&color),
            "secondary_color": b.map_or("#6b655c", |b| b.secondary_color.as_str()),
            "registrations": registrations,
        })
    });
    let org = org.unwrap_or_else(|| {
        json!({"name": tenant.name, "primary_color": color, "secondary_color": "#6b655c",
               "registrations": []})
    });
    let person = match person {
        Some(id) => {
            let found = models::Person::query()
                .filter(models::Person::id.eq(id) & models::Person::deleted_at.is_null())
                .first()
                .await?;
            // un ente (socio, chi paga): il nome al posto di nome e cognome, l'indirizzo in una riga
            let Some(p) = found else {
                let o = models::Organization::find(id)
                    .await?
                    .ok_or(AppError::NotFound)?;
                return document_data(
                    kind,
                    org,
                    json!({
                        "first_name": "", "last_name": o.name, "full_name": o.name,
                        "tax_code": o.tax_code.or(o.vat_number), "birth_date": null, "birth_place": null,
                        "street": o.address, "postal_code": null, "city": null, "province": null,
                        "email": o.email,
                    }),
                    verification_code,
                )
                .await;
            };
            json!({
                "first_name": p.first_name,
                "last_name": p.last_name,
                "full_name": format!("{} {}", p.first_name, p.last_name),
                "tax_code": p.tax_code,
                "birth_date": p.birth_date.map(|d| d.to_string()),
                "birth_place": p.birth_place,
                "street": p.street,
                "postal_code": p.postal_code,
                "city": p.city,
                "province": p.province,
                "email": p.email,
            })
        }
        None => json!({"first_name": "Giulia", "last_name": "Rossi", "full_name": "Giulia Rossi",
                       "tax_code": "RSSGLI12P45L781X", "birth_date": "2012-09-05", "birth_place": "Verona", "street": "Via Roma 1",
                       "postal_code": "37060", "city": "Sona", "province": "VR", "email": null}),
    };
    document_data(kind, org, person, verification_code).await
}

async fn document_data(
    kind: &str,
    org: Value,
    person: Value,
    verification_code: &str,
) -> Result<Value, AppError> {
    let today = crate::tenancy::today().await?;
    let mut data = json!({
        "org": org,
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
pub(crate) fn given(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

pub(crate) fn check(kind: &str, d: &Draft) -> Result<(), AppError> {
    if d.rule
        .is_some_and(|r| !crate::actions::signatures::RULES.contains(&r))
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
        if !crate::actions::template_texts::has_expr(d.html, "content") {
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
    current: &CurrentAccount,
    code: &str,
    fields: Option<Vec<TemplateField>>,
    change: impl FnOnce(&str) -> Result<String, AppError>,
) -> Result<TemplateVersion, AppError> {
    ensure_defaults().await?;
    let last = DocumentTemplate::query()
        .filter(DocumentTemplate::code.eq(code))
        .order_by(DocumentTemplate::version.desc())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let DocumentTemplate {
        kind,
        version: last,
        name,
        paper,
        parent_code: parent,
        subject,
        description,
        html,
        guardian_signature_rule: rule,
        fields: old,
        ..
    } = last;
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
    validate(current, code, &kind, &draft).await?;
    insert(current, code, &kind, last + 1, &draft).await
}

/// Un modello si salva solo se si compone con i dati d'esempio, campi compresi.
pub(crate) async fn validate(
    current: &CurrentAccount,
    code: &str,
    kind: &str,
    d: &Draft<'_>,
) -> Result<(), AppError> {
    // questi modelli ricevono il link per entrare come chi lo aspetta (la cornice delle email anche
    // il loro testo): scriverli vale quanto dare un ruolo
    if kind == "email_layout"
        || kind == "email"
            && (code.starts_with("auth-")
                || crate::actions::notifications::PRIVATE_TEMPLATES.contains(&code))
    {
        current.require(crate::permissions::ROLE_MANAGE).await?;
    }
    if let Some(parent) = d.parent {
        let family = if kind.starts_with("email") {
            "email_layout"
        } else {
            "layout"
        };
        let ok = DocumentTemplate::query()
            .filter(DocumentTemplate::code.eq(parent) & DocumentTemplate::kind.eq(family))
            .exists()
            .await?;
        let builtin = parent == crate::layouts::LETTERHEAD && family == "layout"
            || parent == crate::actions::emails::EMAIL_LAYOUT && family == "email_layout";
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
        return crate::actions::emails::preview(current, kind, code, d.subject, d.html, d.parent)
            .await
            .map(|_| ());
    }
    // i campi di legge possono stare anche nei template sopra (la carta intestata con il codice fiscale)
    let chain = crate::layouts::ancestors(code, d.parent, None).await?;
    let whole = chain
        .iter()
        .fold(d.html.to_owned(), |all, (html, _)| all + html);
    if let Some(field) = crate::actions::template_texts::missing_required(kind, &whole) {
        return Err(AppError::TemplateInvalid(format!(
            "manca il campo obbligatorio {{{{ {field} }}}}"
        )));
    }
    let mut data = context(current, kind, None, "ESEMPIO").await?;
    data["fields"] = sample_values(d.fields, data["today"].as_str().unwrap_or_default());
    sample_engagement(code, &mut data);
    let page = Layout {
        code,
        html: d.html,
        paper: d.paper,
        parent: d.parent,
    };
    compose(page, &data, None).await.map(|_| ())
}

/// La lettera d'incarico si emette dall'incarico: nel controllo e nell'anteprima un incarico d'esempio.
pub(crate) fn sample_engagement(code: &str, data: &mut Value) {
    if code == "lettera-incarico" && data.get("engagement").is_none() {
        data["engagement"] = json!({"role": "Maestro", "classification": "prestazione occasionale",
            "section": "Scuola di musica", "valid_from": "2026-10-01", "valid_to": "2027-05-31",
            "rate": "15,00 € l'ora", "note": "Violino"});
    }
}

pub(crate) fn file(
    bytes: Vec<u8>,
    mime: &'static str,
    disposition: Option<String>,
) -> Result<Response, AppError> {
    let mut res = bytes.into_response();
    res.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    // un modello dell'ente aperto da solo nel browser non esegue script col dominio e la sessione
    if mime.starts_with("text/html") {
        res.headers_mut().insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox"),
        );
    }
    if let Some(d) = disposition {
        res.headers_mut().insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_str(&d).map_err(|e| AppError::Internal(e.to_string()))?,
        );
    }
    Ok(res)
}

pub(crate) async fn insert(
    current: &CurrentAccount,
    code: &str,
    kind: &str,
    version: i32,
    d: &Draft<'_>,
) -> Result<TemplateVersion, AppError> {
    let saved = create!(DocumentTemplate {
        code,
        kind,
        version,
        name: d.name.trim(),
        paper: d.paper,
        parent_code: d.parent,
        html: d.html,
        created_by_account_id: current.id,
        guardian_signature_rule: d.rule,
        fields: serde_json::to_value(d.fields).map_err(|e| AppError::Internal(e.to_string()))?,
        subject: d.subject.map(str::trim),
        description: d.description.map(str::trim),
    })
    .await?;
    // una versione appena nata non ha documenti emessi
    Ok(template_version(saved, 0))
}

pub(crate) fn template_version(t: DocumentTemplate, issued: u64) -> TemplateVersion {
    TemplateVersion {
        id: t.id,
        code: t.code,
        kind: t.kind,
        name: t.name,
        paper: t.paper,
        parent_code: t.parent_code,
        subject: t.subject,
        description: t.description,
        version: t.version,
        html: t.html,
        created_at: to_utc(t.created_at),
        issued: issued.cast_signed(),
        guardian_signature_rule: t.guardian_signature_rule,
        fields: t.fields,
    }
}

/// L'ultima versione del modello `code` e i dati con cui si compone per la persona.
async fn latest_with_data(
    current: &CurrentAccount,
    code: &str,
    person: Uuid,
    extra: Option<Value>,
    verification: &str,
) -> Result<(DocumentTemplate, Value), AppError> {
    let version = crate::layouts::latest(code).await?;
    let mut data = context(current, &version.kind, Some(person), verification).await?;
    if let (Some(Value::Object(add)), Some(target)) = (extra, data.as_object_mut()) {
        target.extend(add);
    }
    Ok((version, data))
}

/// Compone e salva un documento emesso per una persona dall'ultima versione del modello `code`;
/// `extra` aggiunge i dati di chi lo emette (es. l'incarico nella lettera d'incarico).
pub(crate) async fn store(
    current: &CurrentAccount,
    code: &str,
    person: Uuid,
    extra: Option<Value>,
    origin: Option<&str>,
) -> Result<Uuid, AppError> {
    crate::actions::checks::enforce(person, "document").await?;
    let verification = Uuid::new_v4().simple().to_string()[..12].to_uppercase();
    let (version, mut data) = latest_with_data(current, code, person, extra, &verification).await?;
    if let Some(origin) = origin {
        crate::actions::receipts::add_verification(&mut data, origin, &verification)?;
    }
    let source = Layout {
        code,
        html: &version.html,
        paper: version.paper.as_deref(),
        parent: version.parent_code.as_deref(),
    };
    compose(source, &data, None).await?;
    Ok(create!(models::IssuedDocument {
        document_template_id: version.id,
        person_id: person,
        data,
        verification_code: verification,
        issued_by_account_id: current.id,
    })
    .await?
    .id)
}

/// Come `issue_with`, con l'indirizzo e il QR della verifica pubblica (attestati).
pub(crate) async fn issue_verifiable(
    current: &CurrentAccount,
    code: &str,
    person: Uuid,
    extra: Value,
    origin: &str,
) -> Result<Uuid, AppError> {
    ensure_defaults().await?;
    store(current, code, person, Some(extra), Some(origin)).await
}

/// Emette dal modello `code` (l'ultima versione) un documento per la persona con dati in più.
pub(crate) async fn issue_with(
    current: &CurrentAccount,
    code: &str,
    person: Uuid,
    extra: Value,
) -> Result<Uuid, AppError> {
    ensure_defaults().await?;
    store(current, code, person, Some(extra), None).await
}

/// La pagina HTML che `issue_with` emetterebbe, senza salvare niente.
pub(crate) async fn preview_with(
    current: &CurrentAccount,
    code: &str,
    person: Uuid,
    extra: Value,
) -> Result<String, AppError> {
    ensure_defaults().await?;
    Ok(unsaved_page(current, code, person, extra, "ANTEPRIMA")
        .await?
        .html)
}

/// La pagina dall'ultima versione del modello `code`, senza emettere né salvare niente; il modello
/// dev'esserci già (`ensure_defaults`).
pub(crate) async fn unsaved_page(
    current: &CurrentAccount,
    code: &str,
    person: Uuid,
    extra: Value,
    verification: &str,
) -> Result<crate::pdf::Page, AppError> {
    let (version, data) =
        latest_with_data(current, code, person, Some(extra), verification).await?;
    let source = Layout {
        code,
        html: &version.html,
        paper: version.paper.as_deref(),
        parent: version.parent_code.as_deref(),
    };
    let (html, paper) = compose(source, &data, None).await?;
    Ok(crate::pdf::Page {
        html,
        paper,
        pdfa: false,
    })
}

/// Un documento emesso, ricomposto dalla sua versione del modello e dai suoi dati.
pub(crate) struct IssuedPage {
    pub html: String,
    pub format: Paper,
    /// Codice del modello e codice di verifica.
    pub name: String,
}

/// Il documento emesso `id`, per chi può vederlo: la segreteria (`person.read`), o la persona a cui
/// è intestato e la sua famiglia; per gli altri non c'è.
pub(crate) async fn issued_page(current: &CurrentAccount, id: Uuid) -> laravel::Result<IssuedPage> {
    if !crate::permissions::has(current.id, crate::permissions::PERSON_READ).await? {
        let family: Vec<Uuid> = crate::actions::portal::family(current.person_id)
            .await?
            .into_iter()
            .map(|p| p.id)
            .collect();
        let ours = models::IssuedDocument::query()
            .filter(models::IssuedDocument::id.eq(id))
            .filter(models::IssuedDocument::person_id.is_in(&family))
            .exists()
            .await?;
        if !ours {
            return Err(AppError::NotFound.into());
        }
    }
    Ok(issued(id).await?)
}

/// Il documento emesso `id`, per chi ha già controllato il permesso.
pub(crate) async fn issued(id: Uuid) -> Result<IssuedPage, AppError> {
    let doc = models::IssuedDocument::query()
        .with(models::IssuedDocument::document_template)
        .filter(models::IssuedDocument::id.eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let template = &*doc.document_template;
    // i template com'erano quando il documento è stato emesso
    let source = Layout {
        code: &template.code,
        html: &template.html,
        paper: template.paper.as_deref(),
        parent: template.parent_code.as_deref(),
    };
    let (html, format) = compose(source, &doc.data, Some(to_utc(doc.issued_at))).await?;
    let verification = doc.data["document"]["verification_code"]
        .as_str()
        .unwrap_or_default();
    Ok(IssuedPage {
        html,
        format,
        name: format!("{}-{verification}", template.code),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_pagina_html_non_esegue_script() {
        let policy = |mime| {
            let res = file(vec![], mime, None).unwrap();
            res.headers().get(header::CONTENT_SECURITY_POLICY).cloned()
        };
        assert_eq!(policy("text/html; charset=utf-8").unwrap(), "sandbox");
        assert!(policy("application/pdf").is_none());
    }
}
