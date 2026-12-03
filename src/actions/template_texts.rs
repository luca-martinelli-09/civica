//! I campi obbligatori dei modelli: ogni salvataggio, anche dal codice, deve tenere i campi del
//! tipo (la ricevuta senza numero, data, intestatario o totale non si pubblica) [S]. E il permesso
//! di modificare i testi.

use crate::auth::CurrentAccount;
use crate::error::AppError;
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
/// `template.code` comprende `template.edit`.
pub(crate) async fn require_edit(current: &CurrentAccount) -> Result<(), AppError> {
    if has(current.id, TEMPLATE_CODE).await? {
        current.require(TEMPLATE_CODE).await
    } else {
        current.require(TEMPLATE_EDIT).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campi_obbligatori_della_ricevuta() {
        // la ricevuta sta sulla carta intestata, che porta il codice fiscale dell'ente
        let alone = include_str!("../../templates/receipt.html");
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
