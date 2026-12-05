//! Punti di contatto di persone e organizzazioni: controllo e normalizzazione del valore.

use laravel::model::create;
use serde_json::json;
use uuid::Uuid;

use crate::actions::persons::{normalize_phone, valid_email};
use crate::error::AppError;
use crate::models::OptionItem;
use crate::sql::Fetch as _;

const CHANNELS: &[(&str, &str)] = &[
    ("phone", "Telefono"),
    ("email", "Email"),
    ("in_person", "Di persona"),
    ("message", "Messaggio"),
    ("letter", "Lettera"),
    ("social", "Social"),
    ("other", "Altro"),
];

/// Crea al primo uso l'elenco dei canali di contatto; se c'è già, non lo tocca.
pub(crate) async fn ensure_channels(locale: &str) -> Result<(), AppError> {
    // SQL: `on conflict do nothing returning id`: le voci solo a chi crea l'elenco
    let list: Option<Uuid> = crate::sql::query(
        "insert into option_list (code, name_i18n) values ('contact_channels', jsonb_build_object($1::text, 'Canali di contatto'))
         on conflict (tenant_id, code) do nothing returning id",
    )
    .bind(locale)
    .scalar_optional()
    .await?;
    if let Some(list) = list {
        for (sort, (code, label)) in CHANNELS.iter().enumerate() {
            create!(OptionItem {
                option_list_id: list,
                code: *code,
                label_i18n: json!({ locale: label }),
                sort: sort as i32,
            })
            .await?;
        }
    }
    Ok(())
}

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
