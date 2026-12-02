//! IBAN e formati dei file XML per la banca: il controllo dell'IBAN dell'ente e dei collaboratori,
//! gli importi e i testi della distinta dei bonifici (pain.001, `staff`).

/// IBAN senza spazi, in maiuscolo, se il codice di controllo torna (ISO 13616, modulo 97).
pub fn iban(text: &str) -> Option<String> {
    let iban: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if !(15..=34).contains(&iban.len()) || !iban.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let moved = format!("{}{}", &iban[4..], &iban[..4]);
    let mut rest = 0u32;
    for c in moved.chars() {
        let digits = c.to_digit(36)?;
        rest = if digits < 10 {
            (rest * 10 + digits) % 97
        } else {
            (rest * 100 + digits) % 97
        };
    }
    (rest == 1).then_some(iban)
}

pub(crate) fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub(crate) fn euros(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

#[cfg(test)]
mod tests {
    use super::iban;

    #[test]
    fn iban_col_controllo() {
        assert_eq!(
            iban("it60 x054 2811 1010 0000 0123 456").as_deref(),
            Some("IT60X0542811101000000123456")
        );
        assert!(
            iban("IT61X0542811101000000123456").is_none(),
            "controllo sbagliato"
        );
        assert!(iban("IT60").is_none());
    }
}
