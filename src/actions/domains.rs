//! Domini e passaggi fra domini fuori dagli handler: la durata del token di passaggio, la pagina
//! d'arrivo ammessa e l'escape negli indirizzi (usati anche da SSO, OAuth e MCP).

pub(crate) const HANDOFF_SECONDS: i32 = 60;

pub(crate) fn safe_next(next: Option<&str>) -> String {
    match next {
        // solo percorsi locali: niente `//altro.sito` né `/\altro.sito`, e niente `\` o caratteri
        // di controllo che il browser toglie (`/<tab>/altro.sito` diventerebbe `//altro.sito`)
        Some(p)
            if p.starts_with('/')
                && !p.starts_with("//")
                && !p.chars().any(|c| c == '\\' || c.is_control()) =>
        {
            p.to_owned()
        }
        _ => "/".to_owned(),
    }
}

/// La pagina d'arrivo di un passaggio fra domini (`/passaggio`), che chiede la conferma prima di
/// entrare. Il token sta dopo `#`: il browser non lo manda al server, né nei log né nel `Referer`.
pub(crate) fn handoff_url(origin: &str, token: &str, next: Option<&str>) -> String {
    format!(
        "{origin}/passaggio?next={}#token={token}",
        url_escape(&safe_next(next))
    )
}

pub(crate) fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_percorsi_locali_dopo_il_passaggio() {
        assert_eq!(safe_next(Some("/persone?q=a")), "/persone?q=a");
        assert_eq!(safe_next(Some("//evil.example")), "/");
        assert_eq!(safe_next(Some("/\\evil.example")), "/");
        assert_eq!(safe_next(Some("/\t/evil.example")), "/");
        assert_eq!(safe_next(Some("/\n/evil.example")), "/");
        assert_eq!(safe_next(Some("https://evil.example")), "/");
        assert_eq!(safe_next(None), "/");
    }
}
