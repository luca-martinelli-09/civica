//! Template e composizione delle pagine. Un template (`kind = 'layout'`) è la pagina intera, per
//! esempio la carta intestata, con `{{ content }}` dove va chi lo estende; un modello o un altro
//! template lo estendono indicandone il codice. Il formato vuoto si eredita salendo. Un documento
//! emesso si ricompone con le versioni dei template in uso quando è stato emesso.

use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use laravel::db;
use laravel::model::update;
use serde_json::Value;

use crate::actions::document_templates::{paper, prepare, render_body, wrap};
use crate::error::AppError;
use crate::models::DocumentTemplate;
use crate::pdf::Paper;
use crate::support::time::from_utc;

/// Il template di base, che ogni ente ha: la carta intestata con i dati dell'ente.
pub const LETTERHEAD: &str = "carta-intestata";
pub(crate) const LETTERHEAD_HTML: &str = concat!(
    include_str!("../templates/letterhead.html"),
    "\n{{ content }}\n"
);
const MAX_DEPTH: usize = 6;

/// Una pagina da comporre: il suo HTML, il formato proprio (vuoto = dal template) e il template che
/// estende. `code` serve a riconoscere un giro di estensioni (vuoto per i documenti interni).
pub(crate) struct Layout<'a> {
    pub code: &'a str,
    pub html: &'a str,
    pub paper: Option<&'a str>,
    pub parent: Option<&'a str>,
}

/// La versione in uso di un modello o template.
pub(crate) async fn latest(code: &str) -> Result<DocumentTemplate, AppError> {
    DocumentTemplate::query()
        .filter(DocumentTemplate::code.eq(code))
        .order_by(DocumentTemplate::version.desc())
        .first()
        .await?
        .ok_or(AppError::NotFound)
}

/// HTML e formato dei template sopra una pagina, dal più vicino. Per una data passata vale la
/// versione di allora (o la prima, per un documento di prima dei template).
pub(crate) async fn ancestors(
    code: &str,
    parent: Option<&str>,
    as_of: Option<DateTime<Utc>>,
) -> Result<Vec<(String, Option<String>)>, AppError> {
    let mut seen = vec![code.to_owned()];
    let mut chain = vec![];
    let mut next = parent.map(str::to_owned);
    while let Some(c) = next {
        if seen.contains(&c) || chain.len() >= MAX_DEPTH {
            return Err(AppError::TemplateInvalid(format!(
                "i template si estendono in cerchio o troppo a fondo («{c}»)"
            )));
        }
        // la versione di allora: le versioni nate dopo `as_of` vengono per ultime, dalla prima
        let as_of = as_of.map_or_else(|| laravel::now().timestamp(), from_utc);
        let row = DocumentTemplate::query()
            .filter(DocumentTemplate::code.eq(&c))
            .filter(DocumentTemplate::kind.is_in(["layout", "email_layout"]))
            .order_by(
                db::raw!("case when created_at <= {as_of} then version else -version end").desc(),
            )
            .first()
            .await?
            .map(|t| (t.html, t.paper, t.parent_code));
        let (html, paper, parent) = match row {
            Some(r) => r,
            // la carta intestata c'è sempre, anche prima che l'ente apra i modelli
            None if c == LETTERHEAD => (LETTERHEAD_HTML.to_owned(), Some("a4".to_owned()), None),
            None if c == crate::actions::emails::EMAIL_LAYOUT => (
                crate::actions::emails::EMAIL_LAYOUT_HTML.to_owned(),
                None,
                None,
            ),
            None => {
                return Err(AppError::TemplateInvalid(format!(
                    "il template «{c}» non c'è"
                )));
            }
        };
        seen.push(c);
        chain.push((html, paper));
        next = parent;
    }
    Ok(chain)
}

/// Al posto di `{{ content }}` nell'anteprima di un template.
pub(crate) const SAMPLE_CONTENT: &str = "<h1 style=\"font-size: 15pt\">Titolo del documento</h1>\
    <p>Qui va il contenuto del modello che estende questo template: il testo, le tabelle, le firme.</p>";

/// La pagina completa: la pagina, poi ogni template sopra con la pagina al posto di `{{ content }}`.
pub(crate) async fn compose(
    page: Layout<'_>,
    data: &Value,
    as_of: Option<DateTime<Utc>>,
) -> Result<(String, Paper), AppError> {
    compose_with(page, data, as_of, None).await
}

/// Come `compose`; `content` va nel `{{ content }}` della pagina stessa (anteprima di un template).
pub(crate) async fn compose_with(
    page: Layout<'_>,
    data: &Value,
    as_of: Option<DateTime<Utc>>,
    content: Option<String>,
) -> Result<(String, Paper), AppError> {
    let chain = ancestors(page.code, page.parent, as_of).await?;
    let format = page
        .paper
        .map(str::to_owned)
        .or_else(|| chain.iter().find_map(|(_, p)| p.clone()))
        .unwrap_or_else(|| "a4".to_owned());
    let prepared = prepare(data).await?;
    let mut body = render_body(&prepared, page.html, content)?;
    for (html, _) in &chain {
        body = render_body(&prepared, html, Some(body))?;
    }
    Ok((wrap(&body), paper(&format)))
}

/// L'ultima versione del modello `code`, composta con i dati.
pub(crate) async fn render_latest(code: &str, data: &Value) -> Result<(String, Paper), AppError> {
    let v = latest(code).await?;
    let page = Layout {
        code,
        html: &v.html,
        paper: v.paper.as_deref(),
        parent: v.parent_code.as_deref(),
    };
    compose(page, data, None).await
}

/// Un documento interno (preventivo, verbale, nota di credito) sulla carta intestata dell'ente.
pub(crate) async fn on_letterhead(
    html: &str,
    data: &Value,
    as_of: Option<DateTime<Utc>>,
) -> Result<(String, Paper), AppError> {
    let page = Layout {
        code: "",
        html,
        paper: Some("a4"),
        parent: Some(LETTERHEAD),
    };
    compose(page, data, as_of).await
}

/// Il template di base per ogni ente, e le versioni con la vecchia carta intestata fissa
/// (`{{ letterhead }}`) ripubblicate sul template: la stessa pagina, ma la carta intestata si
/// modifica nel template. I documenti già emessi restano con la loro versione.
pub(crate) async fn ensure() -> Result<(), AppError> {
    // SQL: `insert … where not exists` in una sola istruzione (leggere e poi scrivere darebbe doppioni)
    crate::sql::query(
        "insert into document_template (code, kind, version, name, paper, html)
         select $1, 'layout', 1, 'Carta intestata', 'a4', $2
         where not exists (select 1 from document_template where code = $1)",
    )
    .bind(LETTERHEAD)
    .bind(LETTERHEAD_HTML)
    .exec()
    .await?;
    // SQL: come sopra
    crate::sql::query(
        "insert into document_template (code, kind, version, name, html)
         select $1, 'email_layout', 1, 'Email', $2
         where not exists (select 1 from document_template where code = $1)",
    )
    .bind(crate::actions::emails::EMAIL_LAYOUT)
    .bind(crate::actions::emails::EMAIL_LAYOUT_HTML)
    .exec()
    .await?;
    // SQL: `distinct on` per l'ultima versione di ogni modello, copiata con l'HTML cambiato
    crate::sql::query(
        "insert into document_template (code, kind, version, locale, name, paper, html, parent_code,
                                        guardian_signature_rule, fields)
         select code, kind, version + 1, locale, name, paper, replace(html, '{{ letterhead }}', ''), $1,
                guardian_signature_rule, fields
         from (select distinct on (code) * from document_template order by code, version desc) t
         where kind <> 'layout' and parent_code is null and html like '%{{ letterhead }}%'",
    )
    .bind(LETTERHEAD).exec()
    .await?;
    // i segnaposto in inglese come gli altri dati: `content`, `subject`, `fields` (prima in italiano)
    // SQL: come sopra, con le espressioni regolari del database
    crate::sql::query(
        r"insert into document_template (code, kind, version, locale, name, paper, html, parent_code,
                                         guardian_signature_rule, fields, subject, description)
          select code, kind, version + 1, locale, name, paper,
                 regexp_replace(replace(replace(html, '{{ contenuto }}', '{{ content }}'), '{{ oggetto }}', '{{ subject }}'),
                                '([{][{%][^}]*)\mcampi\.', '\1fields.', 'g'),
                 parent_code, guardian_signature_rule, fields, subject, description
          from (select distinct on (code) * from document_template order by code, version desc) t
          where html ~ '[{][{] (contenuto|oggetto) [}][}]' or html ~ '[{][{%][^}]*\mcampi\.'",
    ).exec()
    .await?;
    for (code, description) in DESCRIPTIONS {
        update!(DocumentTemplate::query()
            .filter(DocumentTemplate::code.eq(code))
            .filter(DocumentTemplate::description.is_null())
        {
            description,
        })
        .await?;
    }
    Ok(())
}

/// A cosa servono i template e i modelli che ogni ente trova già fatti.
const DESCRIPTIONS: [(&str, &str); 9] = [
    (
        LETTERHEAD,
        "La pagina dei documenti: intestazione con logo, nome, indirizzo e registri dell'ente.",
    ),
    (
        crate::actions::emails::EMAIL_LAYOUT,
        "La cornice di tutte le email: nome e colori dell'ente attorno al testo.",
    ),
    (
        "ricevuta",
        "La ricevuta di un incasso, con il numero, le voci, il bollo e le detrazioni.",
    ),
    (
        "tessera",
        "La tessera del socio, formato carta di credito, con il QR per la verifica.",
    ),
    (
        "biglietto",
        "Il biglietto di un evento, con il codice da mostrare all'ingresso.",
    ),
    (
        "lettera",
        "Una lettera libera a una persona, con il suo indirizzo.",
    ),
    (
        "verbale-consegna",
        "Il verbale di consegna di un bene in comodato o noleggio, da firmare.",
    ),
    (
        "lettera-incarico",
        "La lettera d'incarico di un collaboratore, con ruolo, periodo e compenso.",
    ),
    (
        "attestato-frequenza",
        "L'attestato che una persona frequenta un'attività, da chiedere anche dal portale.",
    ),
];
