//! Editor visivo dei modelli (analisi §20.4): i testi segnati nel modello con
//! `<!-- testo: nome -->…<!-- /testo -->` si modificano senza toccare il codice, con il solo
//! permesso `template.edit`; impaginazione, condizioni e campi di legge restano dove sono. Ogni
//! salvataggio, anche dal codice, deve tenere i campi obbligatori del tipo (la ricevuta senza
//! numero, data, intestatario o totale non si pubblica) [S].

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use serde::Deserialize;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::document_templates::TemplateVersion;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{TEMPLATE_CODE, TEMPLATE_EDIT, has};

/// Campi che un modello di quel tipo deve contenere, ognuno con le alternative ammesse
/// (l'intestazione o i dati dell'ente). Le diciture del bollo e delle detrazioni restano al
/// commercialista [S].
const REQUIRED: &[(&str, &[&[&str]])] = &[(
    "receipt",
    &[
        &["letterhead", "org.tax_code"],
        &["receipt.number"],
        &["receipt.date"],
        &["person.full_name"],
        &["person.tax_code"],
        &["item.description"],
        &["item.amount"],
        &["receipt.total"],
    ],
)];

/// Tag che i testi modificabili possono contenere, senza attributi.
const TAGS: &[&str] = &[
    "p", "br", "div", "strong", "b", "em", "i", "u", "ul", "ol", "li", "h2", "h3",
];

fn invalid(why: impl Into<String>) -> AppError {
    AppError::TemplateInvalid(why.into())
}

/// `{{ campo …` compare nel modello (con o senza spazi e filtri).
pub(crate) fn has_expr(html: &str, field: &str) -> bool {
    html.match_indices("{{").any(|(i, _)| {
        let rest = html[i + 2..].trim_start();
        rest.strip_prefix(field).is_some_and(|after| {
            after
                .chars()
                .next()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.'))
        })
    })
}

/// Il primo campo obbligatorio che manca, se ne manca uno.
pub(crate) fn missing_required(kind: &str, html: &str) -> Option<&'static str> {
    REQUIRED
        .iter()
        .find(|(k, _)| *k == kind)
        .and_then(|(_, fields)| {
            fields
                .iter()
                .find(|any| !any.iter().any(|f| has_expr(html, f)))
                .map(|any| any[0])
        })
}

const OPEN: &str = "<!-- testo:";
const CLOSE: &str = "<!-- /testo -->";

/// I testi modificabili: nome e posizione del contenuto fra i due segni.
fn sections(html: &str) -> Result<Vec<(String, std::ops::Range<usize>)>, AppError> {
    let mut out = vec![];
    let mut at = 0;
    while let Some(i) = html[at..].find(OPEN).map(|i| i + at) {
        let head_end = html[i..]
            .find("-->")
            .map(|e| i + e + 3)
            .ok_or_else(|| invalid("segno del testo non chiuso"))?;
        let name = html[i + OPEN.len()..head_end - 3].trim().to_owned();
        let end = html[head_end..]
            .find(CLOSE)
            .map(|e| head_end + e)
            .ok_or_else(|| invalid(format!("manca la fine del testo {name}")))?;
        out.push((name, head_end..end));
        at = end + CLOSE.len();
    }
    Ok(out)
}

/// Un testo dall'editor visivo: solo tag di formato senza attributi e campi semplici.
fn clean(name: &str, text: &str) -> Result<(), AppError> {
    let bad = |why: &str| Err(invalid(format!("testo {name}: {why}")));
    if text.contains("{%") || text.contains("{#") || text.contains("<!--") {
        return bad("niente istruzioni del modello");
    }
    for (i, _) in text.match_indices("{{") {
        let Some(end) = text[i..].find("}}") else {
            return bad("campo non chiuso");
        };
        if !text[i + 2..i + end]
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || " _.|".contains(c))
        {
            return bad("campo non ammesso");
        }
    }
    for (i, _) in text.match_indices('<') {
        let Some(end) = text[i..].find('>') else {
            return bad("tag non chiuso");
        };
        let tag = text[i + 1..i + end]
            .trim_start_matches('/')
            .trim_end_matches('/')
            .trim();
        if !TAGS.contains(&tag) {
            return bad(&format!("tag non ammesso <{tag}>"));
        }
    }
    Ok(())
}

/// Il modello con i testi sostituiti; un testo che il modello non ha è un errore.
fn apply(html: &str, texts: &[SectionText]) -> Result<String, AppError> {
    let found = sections(html)?;
    for t in texts {
        clean(&t.name, &t.html)?;
        if !found.iter().any(|(n, _)| *n == t.name) {
            return Err(invalid(format!("il modello non ha il testo {}", t.name)));
        }
    }
    let mut out = String::with_capacity(html.len());
    let mut last = 0;
    for (name, range) in found {
        out.push_str(&html[last..range.start]);
        match texts.iter().find(|t| t.name == name) {
            Some(t) => {
                out.push('\n');
                out.push_str(t.html.trim());
                out.push('\n');
            }
            None => out.push_str(&html[range.clone()]),
        }
        last = range.end;
    }
    out.push_str(&html[last..]);
    Ok(out)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SectionText {
    pub name: String,
    pub html: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TextsInput {
    pub texts: Vec<SectionText>,
    /// Campi da scrivere all'emissione; assenti = restano quelli della versione di prima.
    #[serde(default)]
    pub fields: Option<Vec<crate::document_templates::TemplateField>>,
}

/// Pubblica una nuova versione cambiando solo i testi modificabili dell'ultima.
/// Permesso `template.edit` (o `template.code`).
#[utoipa::path(post, path = "/document-templates/{code}/texts", tag = "documents",
    params(("code" = String, Path)), request_body = TextsInput, security(("session" = [])),
    responses((status = 201, body = TemplateVersion),
              (status = 400, body = ErrorBody, description = "`template.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn texts(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(code): Path<String>,
    Json(t): Json<TextsInput>,
) -> Result<(StatusCode, Json<TemplateVersion>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    require_edit(&mut tx, &current).await?;
    let saved = crate::document_templates::republish(&mut tx, &current, &code, t.fields, |html| {
        apply(html, &t.texts)
    })
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// `template.code` comprende `template.edit`.
pub(crate) async fn require_edit(
    conn: &mut sqlx::PgConnection,
    current: &CurrentAccount,
) -> Result<(), AppError> {
    if has(conn, current.id, TEMPLATE_CODE).await? {
        current.require(conn, TEMPLATE_CODE).await
    } else {
        current.require(conn, TEMPLATE_EDIT).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTER: &str = "<p>{{ person.full_name }}</p>\n<!-- testo: apertura -->\n<p>Ciao</p>\n<!-- /testo -->\n{% if x %}<b>x</b>{% endif %}\n<!-- testo: chiusura -->Saluti<!-- /testo -->";

    #[test]
    fn sostituisce_solo_i_testi() {
        let out = apply(
            LETTER,
            &[SectionText {
                name: "apertura".into(),
                html: "<p>Gentile <strong>{{ person.first_name }}</strong>,</p>".into(),
            }],
        )
        .unwrap();
        assert!(out.contains("<strong>{{ person.first_name }}</strong>"));
        assert!(!out.contains("<p>Ciao</p>"));
        assert!(out.contains("{% if x %}") && out.contains("Saluti"));
        assert_eq!(sections(&out).unwrap().len(), 2);
    }

    #[test]
    fn rifiuta_istruzioni_e_attributi() {
        for bad in [
            "{% if a %}x{% endif %}",
            "<p onclick=\"x\">a</p>",
            "<script>x</script>",
            "{{ a() }}",
            "<!-- testo: x -->",
        ] {
            let r = apply(
                LETTER,
                &[SectionText {
                    name: "apertura".into(),
                    html: bad.into(),
                }],
            );
            assert!(r.is_err(), "{bad}");
        }
        assert!(
            apply(
                LETTER,
                &[SectionText {
                    name: "manca".into(),
                    html: "a".into()
                }]
            )
            .is_err()
        );
    }

    #[test]
    fn campi_obbligatori_della_ricevuta() {
        // la ricevuta sta sulla carta intestata, che porta il codice fiscale dell'ente
        let alone = include_str!("../templates/receipt.html");
        assert_eq!(missing_required("receipt", alone), Some("letterhead"));
        let receipt = format!("{alone}{}", crate::layouts::LETTERHEAD_HTML);
        let receipt = receipt.as_str();
        assert_eq!(missing_required("receipt", receipt), None);
        let without = receipt.replace("{{ receipt.number }}", "");
        assert_eq!(
            missing_required("receipt", &without),
            Some("receipt.number")
        );
        assert_eq!(missing_required("letter", ""), None);
        // o dalla vecchia carta intestata fissa
        assert_eq!(
            missing_required("receipt", &format!("{alone}{{{{ letterhead }}}}")),
            None
        );
        assert!(has_expr("{{receipt.total|money}}", "receipt.total"));
        assert!(!has_expr("{{ receipt.totale }}", "receipt.total"));
    }
}
