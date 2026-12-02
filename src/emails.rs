//! Email in HTML. Ogni notifica (`booking`, `auth-invite`, …) ha un testo di sistema in Fluent; l'ente
//! può farne un modello email (`kind = 'email'`, il codice è la notifica) con oggetto e testo in
//! MiniJinja, partendo dal testo di sistema convertito. Il testo, di sistema o dell'ente, va nel
//! template email (`email_layout`) al posto di `{{ content }}`; accanto all'HTML parte il testo semplice.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use fluent_syntax::ast::{
    Entry, Expression, InlineExpression, Pattern, PatternElement, Resource, VariantKey,
};
use serde::Serialize;
use serde_json::{Map, Value, json};
use sqlx::PgConnection;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::i18n::{BASE_LOCALE, SOURCES};
use crate::layouts::{Layout, compose_with};
use crate::messages::SECRET_PREFIX;
use crate::permissions::{PERSON_READ, TEMPLATE_CODE};
use crate::templates;

/// Il template email di base, che ogni ente ha.
pub const EMAIL_LAYOUT: &str = "email";
pub(crate) const EMAIL_LAYOUT_HTML: &str = include_str!("../templates/email_layout.html");

static RESOURCES: LazyLock<HashMap<&'static str, Resource<&'static str>>> = LazyLock::new(|| {
    SOURCES
        .iter()
        .map(|(locale, source)| {
            let resource = fluent_syntax::parser::parse(*source).unwrap_or_else(|(r, _)| r);
            (*locale, resource)
        })
        .collect()
});

fn pattern(locale: &str, id: &str) -> Option<&'static Pattern<&'static str>> {
    [locale, BASE_LOCALE].iter().find_map(|l| {
        RESOURCES.get(*l)?.body.iter().find_map(|e| match e {
            Entry::Message(m) if m.id.name == id => m.value.as_ref(),
            _ => None,
        })
    })
}

/// Le notifiche che partono per email: le chiavi `<codice>-subject` dei testi di sistema.
pub fn catalog() -> Vec<&'static str> {
    RESOURCES[BASE_LOCALE]
        .body
        .iter()
        .filter_map(|e| match e {
            Entry::Message(m) => m.id.name.strip_suffix("-subject"),
            _ => None,
        })
        .filter(|code| pattern(BASE_LOCALE, &format!("{code}-body")).is_some())
        .collect()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Il testo Fluent in MiniJinja: `{ $nome }` → `{{ nome }}`, le scelte → `{% if %}`.
fn jinja(p: &Pattern<&str>, html: bool) -> String {
    let mut out = String::new();
    for el in &p.elements {
        match el {
            PatternElement::TextElement { value } if html => out.push_str(&escape(value)),
            PatternElement::TextElement { value } => out.push_str(value),
            PatternElement::Placeable { expression } => out.push_str(&expr(expression, html)),
        }
    }
    out
}

fn expr(e: &Expression<&str>, html: bool) -> String {
    match e {
        Expression::Inline(InlineExpression::VariableReference { id }) => {
            format!("{{{{ {} }}}}", id.name)
        }
        Expression::Inline(InlineExpression::StringLiteral { value }) => (*value).to_owned(),
        Expression::Inline(InlineExpression::NumberLiteral { value }) => (*value).to_owned(),
        Expression::Select {
            selector: InlineExpression::VariableReference { id },
            variants,
        } => {
            let mut out = String::new();
            let mut first = true;
            for v in variants.iter().filter(|v| !v.default) {
                let key = match &v.key {
                    VariantKey::Identifier { name } => format!("\"{name}\""),
                    VariantKey::NumberLiteral { value } => (*value).to_owned(),
                };
                let word = if first { "if" } else { "elif" };
                out.push_str(&format!("{{% {word} {} == {key} %}}", id.name));
                out.push_str(&jinja(&v.value, html));
                first = false;
            }
            if let Some(d) = variants.iter().find(|v| v.default) {
                if !first {
                    out.push_str("{% else %}");
                }
                out.push_str(&jinja(&d.value, html));
            }
            if !first {
                out.push_str("{% endif %}");
            }
            out
        }
        _ => String::new(),
    }
}

/// Paragrafi HTML dal testo: le righe vuote separano, un link da solo diventa cliccabile.
fn paragraphs(text: &str) -> String {
    text.split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let var = p
                .strip_prefix("{{ ")
                .and_then(|v| v.strip_suffix(" }}"))
                .filter(|v| !v.contains(' '));
            match var {
                Some(v) if ["link", "url", "unsubscribe"].iter().any(|w| v.contains(w)) => {
                    format!("<p><a href=\"{{{{ {v} }}}}\">{{{{ {v} }}}}</a></p>")
                }
                _ => format!("<p style=\"white-space: pre-line;\">{p}</p>"),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Oggetto e testo HTML di sistema di una notifica, in MiniJinja: il punto di partenza di un modello.
pub(crate) fn default_sources(locale: &str, code: &str) -> Option<(String, String)> {
    let subject = pattern(locale, &format!("{code}-subject"))?;
    let body = pattern(locale, &format!("{code}-body"))?;
    Some((jinja(subject, false), paragraphs(&jinja(body, true))))
}

fn collect(p: &Pattern<&str>, out: &mut Vec<String>) {
    for el in &p.elements {
        if let PatternElement::Placeable { expression } = el {
            match expression {
                Expression::Inline(InlineExpression::VariableReference { id }) => {
                    out.push(id.name.to_owned());
                }
                Expression::Select { selector, variants } => {
                    if let InlineExpression::VariableReference { id } = selector {
                        out.push(id.name.to_owned());
                    }
                    for v in variants {
                        collect(&v.value, out);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Valori d'esempio per l'anteprima: `[nome]` per ogni argomento della notifica.
pub(crate) fn sample(code: &str) -> Map<String, Value> {
    let mut names = vec![];
    for part in ["subject", "body"] {
        if let Some(p) = pattern(BASE_LOCALE, &format!("{code}-{part}")) {
            collect(p, &mut names);
        }
    }
    names
        .into_iter()
        .map(|n| {
            let v = json!(format!("[{n}]"));
            (n, v)
        })
        .collect()
}

/// Gli argomenti del payload, senza il prefisso dei segreti.
fn args(payload: &Value) -> Map<String, Value> {
    payload
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| v.is_string() || v.is_number())
        .map(|(k, v)| {
            (
                k.strip_prefix(SECRET_PREFIX).unwrap_or(k).to_owned(),
                v.clone(),
            )
        })
        .collect()
}

/// Nome, indirizzo e colori dell'ente per la cornice.
pub(crate) async fn org(conn: &mut PgConnection, fallback: &str) -> Result<Value, AppError> {
    let org: Option<Value> = sqlx::query_scalar(
        "select jsonb_build_object('name', e.name, 'address', e.address, 'tax_code', e.tax_code,
                'primary_color', coalesce(b.primary_color, '#1f1d1a'),
                'secondary_color', coalesce(b.secondary_color, '#6b655c'))
         from legal_entity e left join branding b on b.tenant_id = e.tenant_id and b.legal_entity_id = e.id
         order by e.created_at limit 1",
    )
    .fetch_optional(conn)
    .await?;
    Ok(org.unwrap_or_else(
        || json!({"name": fallback, "primary_color": "#1f1d1a", "secondary_color": "#6b655c"}),
    ))
}

/// Il testo semplice da un HTML: a capo ai paragrafi, senza tag.
fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    let spaced = html
        .replace("<br>", "\n")
        .replace("</p>", "\n\n")
        .replace("</div>", "\n");
    for c in spaced.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    let text = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#x2f;", "/")
        .replace("&amp;", "&");
    text.lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n")
        .split("\n\n\n")
        .collect::<Vec<_>>()
        .join("\n\n")
        .trim()
        .to_owned()
}

pub(crate) struct Composed {
    pub subject: String,
    pub text: String,
    pub html: String,
}

/// Oggetto, testo semplice e HTML di una notifica, col modello dell'ente se c'è.
pub(crate) async fn compose(
    conn: &mut PgConnection,
    code: &str,
    locale: &str,
    payload: &Value,
    source: Option<(&str, &str, Option<&str>)>,
) -> Result<Composed, AppError> {
    let args = args(payload);
    let tenant = args
        .get("tenant")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let custom: Option<(String, String, Option<String>)> = match source {
        Some((s, h, p)) => Some((s.to_owned(), h.to_owned(), p.map(str::to_owned))),
        None => sqlx::query_as(
            "select subject, html, parent_code from document_template where code = $1 and kind = 'email'
             order by version desc limit 1",
        )
        .bind(code)
        .fetch_optional(&mut *conn)
        .await?,
    };
    let is_custom = custom.is_some();
    let (subject_src, body_src, parent) = match custom {
        Some(c) => c,
        None => {
            let (s, b) = default_sources(locale, code)
                .ok_or_else(|| AppError::Internal(format!("notifica sconosciuta: {code}")))?;
            (s, b, Some(EMAIL_LAYOUT.to_owned()))
        }
    };
    let mut data = Value::Object(args);
    data["org"] = org(conn, &tenant).await?;
    let subject = templates::render_text(&subject_src, &data)
        .map_err(|e| AppError::TemplateInvalid(format!("oggetto: {e}")))?;
    data["subject"] = json!(subject);
    let page = Layout {
        code,
        html: &body_src,
        paper: None,
        parent: parent.as_deref(),
    };
    let (html, _) = compose_with(conn, page, &data, None, None).await?;
    let text = if is_custom {
        let body = templates::render(&body_src, &data).map_err(AppError::TemplateInvalid)?;
        plain(&body)
    } else {
        crate::messages::render(code, locale, payload).1
    };
    Ok(Composed {
        subject: subject.trim().to_owned(),
        text,
        html,
    })
}

const SAMPLE_TEXT: &str = "<p>Ciao Giulia,</p>\n<p>qui va il testo della notifica: una prenotazione, \
    un invito, un promemoria.</p>";

/// La pagina HTML di un modello o template email con dati d'esempio (anteprima e controllo prima
/// di salvare).
pub(crate) async fn preview(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    kind: &str,
    code: &str,
    subject: Option<&str>,
    html: &str,
    parent: Option<&str>,
) -> Result<String, AppError> {
    let tenant = &current.tenant.name;
    if kind == "email_layout" {
        let data = json!({"org": org(conn, tenant).await?, "subject": "Oggetto d'esempio"});
        let page = Layout {
            code,
            html,
            paper: None,
            parent,
        };
        return compose_with(conn, page, &data, None, Some(SAMPLE_TEXT.to_owned()))
            .await
            .map(|(h, _)| h);
    }
    let mut payload = Value::Object(sample(code));
    payload["tenant"] = json!(tenant);
    let source = (subject.unwrap_or_default(), html, parent);
    compose(
        conn,
        code,
        &current.tenant.default_locale,
        &payload,
        Some(source),
    )
    .await
    .map(|c| c.html)
}

/// Un dato che il testo di una notifica può usare.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Placeholder {
    /// Come si scrive: `name` diventa `{{ name }}`.
    pub name: String,
    pub description: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct EmailNotice {
    /// Il codice della notifica, anche codice del suo modello email.
    pub code: String,
    pub name: String,
    /// Quando parte e a chi.
    pub description: String,
    /// Versione del modello dell'ente; assente = testo di sistema.
    pub version: Option<i32>,
    /// I dati che oggetto e testo possono usare.
    pub placeholders: Vec<Placeholder>,
}

fn notice(locale: &str, code: &str, version: Option<i32>) -> EmailNotice {
    let t = |id: String| crate::i18n::t(locale, &id, &[]);
    let mut names: Vec<String> = sample(code).into_iter().map(|(k, _)| k).collect();
    // in ordine alfabetico, come quando la mappa di serde_json era ordinata (prima di Laravel)
    names.sort();
    names.extend(["subject".to_owned(), "org".to_owned()]);
    EmailNotice {
        code: code.to_owned(),
        name: t(format!("notice-{code}-name")),
        description: t(format!("notice-{code}-description")),
        version,
        placeholders: names
            .into_iter()
            .map(|n| Placeholder {
                description: t(format!("email-arg-{n}")),
                name: n,
            })
            .collect(),
    }
}

/// Le notifiche per email, con il modello dell'ente se l'ha fatto. Permesso `person.read`.
#[utoipa::path(get, path = "/email-notices", tag = "documents", security(("session" = [])),
    responses((status = 200, body = Vec<EmailNotice>)))]
pub async fn notices(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<EmailNotice>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let versions: HashMap<String, i32> = sqlx::query_as(
        "select code, max(version) from document_template where kind = 'email' group by code",
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    tx.commit().await?;
    let locale = &current.tenant.default_locale;
    let mut list: Vec<EmailNotice> = catalog()
        .into_iter()
        .map(|code| notice(locale, code, versions.get(code).copied()))
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Json(list))
}

/// Fa il modello email di una notifica dal testo di sistema, nel template email di base: da lì si
/// modifica come gli altri modelli. Permesso `template.code`.
#[utoipa::path(post, path = "/email-notices/{code}/customize", tag = "documents", params(("code" = String, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Fatto (o c'era già)"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn customize(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(code): Path<String>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, TEMPLATE_CODE).await?;
    crate::document_templates::ensure_defaults(&mut tx).await?;
    let (subject, html) =
        default_sources(&current.tenant.default_locale, &code).ok_or(AppError::NotFound)?;
    let info = notice(&current.tenant.default_locale, &code, None);
    sqlx::query(
        "insert into document_template (code, kind, version, name, subject, html, parent_code, created_by_account_id,
                                        description)
         select $1, 'email', 1, $2, $3, $4, $5, $6, $7
         where not exists (select 1 from document_template where code = $1)",
    )
    .bind(&code)
    .bind(&info.name)
    .bind(&subject)
    .bind(&html)
    .bind(EMAIL_LAYOUT)
    .bind(current.id)
    .bind(&info.description)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn testo_di_sistema_in_minijinja() {
        assert!(catalog().contains(&"booking"));
        let (subject, body) = default_sources("it", "booking").unwrap();
        assert!(
            subject.starts_with("{% if status == \"held\" %}Prenotazione da pagare"),
            "{subject}"
        );
        assert!(
            subject.ends_with("{% endif %} · {{ space }} · {{ tenant }}"),
            "{subject}"
        );
        assert!(
            body.contains("<p style=\"white-space: pre-line;\">Ciao {{ name }},</p>"),
            "{body}"
        );
        assert!(
            body.contains("<p><a href=\"{{ link }}\">{{ link }}</a></p>"),
            "{body}"
        );
        let data = json!({"status": "pending", "space": "Sala", "tenant": "Banda", "name": "Ada",
                          "when": "lunedì", "code": "X", "link": "https://x/y"});
        assert_eq!(
            templates::render_text(&subject, &data).unwrap(),
            "Prenotazione ricevuta · Sala · Banda"
        );
        let html = templates::render(&body, &data).unwrap();
        assert!(
            html.contains("abbiamo ricevuto la tua prenotazione di Sala il lunedì"),
            "{html}"
        );
        let text = plain(&html);
        assert!(text.starts_with("Ciao Ada,\n\nabbiamo ricevuto"), "{text}");
        assert!(sample("booking").contains_key("status"));
    }
}
