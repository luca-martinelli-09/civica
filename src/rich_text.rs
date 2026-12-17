//! Testi formattati scritti nell'ente (informative, avvisi): HTML ridotto ai tag dell'editor delle
//! pagine. Quelli di prima sono testo semplice e restano così nel database: `html` li legge
//! entrambi, e ciò che esce dall'API passa sempre di qui, anche se nel database ci fosse altro.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// I tag con cui comincia un testo formattato; tutto il resto è testo semplice.
const BLOCKS: &[&str] = &["p", "h2", "h3", "ul", "ol", "table"];

static CLEANER: LazyLock<ammonia::Builder<'static>> = LazyLock::new(|| {
    let mut b = ammonia::Builder::empty();
    b.tags(HashSet::from([
        "p", "br", "h2", "h3", "strong", "b", "em", "i", "u", "a", "ul", "ol", "li", "table",
        "thead", "tbody", "tr", "th", "td",
    ]))
    .clean_content_tags(HashSet::from(["script", "style"]))
    .tag_attributes(HashMap::from([
        ("a", HashSet::from(["href"])),
        ("ol", HashSet::from(["start"])),
        ("th", HashSet::from(["colspan", "rowspan"])),
        ("td", HashSet::from(["colspan", "rowspan"])),
    ]))
    .url_schemes(HashSet::from(["http", "https", "mailto", "tel"]))
    .url_relative(ammonia::UrlRelative::Deny)
    .set_tag_attribute_value("a", "target", "_blank")
    .link_rel(Some("noopener noreferrer"));
    b
});

fn is_html(text: &str) -> bool {
    let Some(rest) = text.trim_start().strip_prefix('<') else {
        return false;
    };
    let name: String = rest
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    BLOCKS.contains(&name.to_ascii_lowercase().as_str())
        && rest[name.len()..].starts_with(['>', ' ', '/'])
}

/// Il testo in HTML sicuro: ripulito se è già formattato, altrimenti coi suoi paragrafi e a capo.
/// Applicarla due volte non cambia niente.
pub fn html(text: &str) -> String {
    if is_html(text) {
        return CLEANER.clean(text.trim()).to_string();
    }
    let lines = text.replace("\r\n", "\n");
    let mut paragraphs: Vec<Vec<&str>> = vec![vec![]];
    for line in lines.trim().lines().map(str::trim) {
        match paragraphs.last_mut() {
            Some(last) if !line.is_empty() => last.push(line),
            Some(last) if !last.is_empty() => paragraphs.push(vec![]),
            _ => {}
        }
    }
    let paragraphs: String = paragraphs
        .iter()
        .filter(|p| !p.is_empty())
        .map(|p| {
            let lines: Vec<String> = p.iter().map(|l| escape(l)).collect();
            format!("<p>{}</p>", lines.join("<br>"))
        })
        .collect();
    CLEANER.clean(&paragraphs).to_string()
}

/// Per i campi dell'API: `#[serde(serialize_with = "crate::rich_text::serialize")]`.
pub fn serialize<S: serde::Serializer>(text: &str, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&html(text))
}

/// Non c'è niente da leggere: vuoto, o solo tag.
pub fn is_blank(text: &str) -> bool {
    plain(&html(text)).is_empty()
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// L'HTML di `html` per un'email: i programmi di posta leggono solo gli stili scritti sui tag.
pub(crate) fn for_email(html: &str) -> String {
    const CELL: &str = "style=\"border: 1px solid #d6d3cd; padding: 6px 8px; text-align: left; vertical-align: top;\"";
    html.replace(
        "<table>",
        "<table style=\"border-collapse: collapse; width: 100%; margin: 0 0 12px;\">",
    )
    .replace("<td", &format!("<td {CELL}"))
    .replace("<th>", &format!("<th {CELL}>"))
    .replace("<th ", &format!("<th {CELL} "))
    .replace("<p>", "<p style=\"margin: 0 0 8px;\">")
    .replace(
        "<h2>",
        "<h2 style=\"font-size: 18px; margin: 16px 0 8px;\">",
    )
    .replace(
        "<h3>",
        "<h3 style=\"font-size: 16px; margin: 12px 0 8px;\">",
    )
}

/// Il testo semplice da un HTML: a capo ai paragrafi, elenchi con trattini e numeri, celle separate
/// da «·», l'indirizzo dei link fra parentesi.
pub(crate) fn plain(html: &str) -> String {
    let mut out = String::new();
    // gli elenchi aperti: il prossimo numero, o niente per i puntati
    let mut lists: Vec<Option<usize>> = vec![];
    let mut cells = 0_usize;
    let mut link: Option<(String, usize)> = None;
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(len) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = &rest[start + 1..start + len];
        rest = &rest[start + len + 1..];
        let name = tag
            .split([' ', '\n'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let compact = cells > 0 || !lists.is_empty();
        match name.trim_end_matches('/') {
            "br" if cells > 0 => out.push(' '),
            "br" => out.push('\n'),
            "ul" => {
                lists.push(None);
                line_break(&mut out);
            }
            "ol" => {
                lists.push(Some(
                    attribute(tag, "start")
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(1),
                ));
                line_break(&mut out);
            }
            "li" => match lists.last_mut() {
                Some(Some(n)) => {
                    out.push_str(&format!("{n}. "));
                    *n += 1;
                }
                _ => out.push_str("- "),
            },
            "/ul" | "/ol" => {
                lists.pop();
                if lists.is_empty() {
                    out.push('\n');
                }
            }
            "td" | "th" => {
                cells += 1;
                if !out.is_empty() && !out.ends_with('\n') {
                    out.truncate(out.trim_end().len());
                    out.push_str(" · ");
                }
            }
            "/td" | "/th" => cells = cells.saturating_sub(1),
            "/p" if cells > 0 => out.push(' '),
            "/p" | "/li" | "/tr" | "/div" if compact || name != "/p" => line_break(&mut out),
            "/p" | "/h1" | "/h2" | "/h3" | "/table" => out.push_str("\n\n"),
            "a" => link = attribute(tag, "href").map(|href| (href, out.len())),
            "/a" => {
                if let Some((href, from)) = link.take()
                    && !href.contains(out[from..].trim())
                {
                    out.push_str(&format!(" ({href})"));
                }
            }
            _ => {}
        }
    }
    out.push_str(rest);
    let text = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#x2f;", "/")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    let mut lines: Vec<&str> = vec![];
    for line in text.lines().map(str::trim) {
        // mai più di una riga vuota di fila
        if !line.is_empty() || lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_owned()
}

fn line_break(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let value = tag.split_once(&format!(" {name}=\""))?.1;
    Some(value.split('"').next()?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_testo_semplice_di_prima_tiene_paragrafi_e_a_capo() {
        let old = "1. Titolare\r\nVia Roma <1> & C.\n\n\nFine ";
        let new = html(old);
        assert_eq!(
            new,
            "<p>1. Titolare<br>Via Roma &lt;1&gt; &amp; C.</p><p>Fine</p>"
        );
        assert_eq!(html(&new), new, "due volte è come una");
        assert_eq!(plain(&new), "1. Titolare\nVia Roma <1> & C.\n\nFine");
        // un testo che comincia con un tag qualsiasi non è formattato: si vede com'è scritto
        assert_eq!(html("<b>x</b>"), "<p>&lt;b&gt;x&lt;/b&gt;</p>");
        assert_eq!(html("<pippo"), "<p>&lt;pippo</p>");
    }

    #[test]
    fn solo_i_tag_dell_editor() {
        let dirty = "<p onclick=\"x()\" style=\"color:red\">Ciao <script>alert(1)</script>\
            <img src=x onerror=alert(1)><strong>Ada</strong> <a href=\"javascript:alert(1)\">qui</a> \
            <a href=\"https://esempio.it\">là</a></p><iframe src=\"https://x\"></iframe>";
        let clean = html(dirty);
        for bad in ["onclick", "style", "script", "alert", "img", "iframe"] {
            assert!(!clean.contains(bad), "{bad}: {clean}");
        }
        assert!(clean.contains("<strong>Ada</strong>"), "{clean}");
        assert!(clean.contains("href=\"https://esempio.it\""), "{clean}");
        assert!(clean.contains("rel=\"noopener noreferrer\""), "{clean}");
        assert_eq!(html(&clean), clean, "due volte è come una");
        assert!(is_blank("<p></p><p><br></p>") && is_blank(" \n") && !is_blank("<p>a</p>"));
    }

    #[test]
    fn tabelle_elenchi_e_link_in_testo_semplice() {
        let rich = html(
            "<h2>Finalità</h2><table><tbody><tr><th><p>Cosa</p></th><th><p>Base</p></th></tr>\
             <tr><td colspan=\"1\"><p>Soci</p></td><td><p>Contratto</p></td></tr></tbody></table>\
             <ol start=\"3\"><li><p>tre</p></li><li><p>quattro</p></li></ol><ul><li><p>punto</p></li></ul>\
             <p>Vedi <a href=\"https://esempio.it/a?b=1&amp;c=2\">il sito</a> o \
             <a href=\"mailto:a@b.it\">a@b.it</a>.</p>",
        );
        assert_eq!(
            plain(&rich),
            "Finalità\n\nCosa · Base\nSoci · Contratto\n\n3. tre\n4. quattro\n\n- punto\n\n\
             Vedi il sito (https://esempio.it/a?b=1&c=2) o a@b.it."
        );
        let email = for_email(&rich);
        assert!(email.contains("<th style=\"border") && email.contains("<td style=\"border"));
        assert!(
            email.contains("colspan=\"1\"") && email.contains("<thead") == rich.contains("<thead")
        );
    }
}
