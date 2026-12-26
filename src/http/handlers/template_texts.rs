//! Editor visivo dei modelli (analisi §20.4): i testi segnati nel modello con
//! `<!-- testo: nome -->…<!-- /testo -->` si modificano senza toccare il codice, con il solo
//! permesso `template.edit`; impaginazione, condizioni e campi di legge restano dove sono. I campi
//! obbligatori del tipo sono in `actions::template_texts`.

use crate::http::Valid;
use laravel::http::Created;
use laravel::prelude::Params;

use crate::actions::document_templates::TemplateVersion;
use crate::actions::template_texts::require_edit;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

/// Tag che i testi modificabili possono contenere, senza attributi.
const TAGS: &[&str] = &[
    "p", "br", "div", "strong", "b", "em", "i", "u", "ul", "ol", "li", "h2", "h3",
];

fn invalid(why: impl Into<String>) -> AppError {
    AppError::TemplateInvalid(why.into())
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
/// I filtri dei modelli che un testo può usare.
const FILTERS: &[&str] = &["date", "money"];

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
        // solo i filtri di presentazione: `safe` toglierebbe la protezione dall'HTML
        if !text[i + 2..i + end]
            .split('|')
            .skip(1)
            .all(|f| FILTERS.contains(&f.trim()))
        {
            return bad("filtro non ammesso");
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

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct SectionText {
    pub name: String,
    pub html: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TextsInput {
    pub texts: Vec<SectionText>,
    /// Campi da scrivere all'emissione; assenti = restano quelli della versione di prima.
    #[serde(default)]
    pub fields: Option<Vec<crate::actions::document_templates::TemplateField>>,
}

/// Pubblica una nuova versione cambiando solo i testi modificabili dell'ultima.
/// Permesso `template.edit` (o `template.code`).
#[utoipa::path(post, path = "/document-templates/{code}/texts", tag = "documents",
    params(("code" = String, Path)), request_body = TextsInput, security(("session" = [])),
    responses((status = 201, body = TemplateVersion),
              (status = 400, body = ErrorBody, description = "`template.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(code): Params<String>,
    Valid(t): Valid<TextsInput>,
) -> laravel::Result<Created<TemplateVersion>> {
    require_edit(&current).await?;
    let saved = crate::actions::document_templates::republish(&current, &code, t.fields, |html| {
        apply(html, &t.texts)
    })
    .await?;
    Ok(Created(saved))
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
}
