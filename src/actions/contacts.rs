//! Punti di contatto di persone e organizzazioni: controllo e normalizzazione del valore.

use crate::actions::persons::{normalize_phone, valid_email};
use crate::error::AppError;

/// Valore pronto da salvare, secondo il tipo di recapito.
pub(crate) fn clean_value(kind: &str, raw: &str) -> Result<String, AppError> {
    let raw = raw.trim();
    match kind {
        "email" | "pec" => {
            let email = raw.to_lowercase();
            valid_email(&email)
                .then_some(email)
                .ok_or(AppError::ContactEmailInvalid)
        }
        "phone" => normalize_phone(raw).ok_or(AppError::ContactPhoneInvalid),
        "website" => {
            let url = if raw.contains("://") {
                raw.to_owned()
            } else {
                format!("https://{raw}")
            };
            let host = url
                .strip_prefix("https://")
                .or_else(|| url.strip_prefix("http://"))
                .and_then(|rest| rest.split(['/', '?', '#']).next())
                .unwrap_or_default();
            (host.contains('.') && !host.chars().any(char::is_whitespace) && !url.contains(' '))
                .then_some(url)
                .ok_or(AppError::ContactUrlInvalid)
        }
        "social" | "other" if !raw.is_empty() => Ok(raw.to_owned()),
        "social" | "other" => Err(AppError::ContactValueRequired),
        _ => Err(AppError::ContactKindInvalid),
    }
}

#[cfg(test)]
mod tests {
    use super::clean_value;

    #[test]
    fn valori() {
        assert_eq!(clean_value("email", " A@B.it ").unwrap(), "a@b.it");
        assert_eq!(
            clean_value("website", "example.org/x").unwrap(),
            "https://example.org/x"
        );
        assert_eq!(
            clean_value("website", "http://example.org").unwrap(),
            "http://example.org"
        );
        assert!(clean_value("website", "ftp://example.org").is_err());
        assert!(clean_value("website", "nodot").is_err());
        assert!(clean_value("social", "  ").is_err());
        assert!(clean_value("fax", "1").is_err());
    }
}
