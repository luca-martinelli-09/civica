//! Comunicazioni in uscita: ogni messaggio si scrive in `message` (storico della persona) e
//! si accoda un job; il worker lo compone nella lingua del destinatario e lo invia.

use laravel::db::{self, col, values};
use laravel::model::create;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::i18n;
use crate::models::Message;

/// Chiavi del payload che contengono segreti (link con token): tolte dopo l'invio.
pub const SECRET_PREFIX: &str = "secret_";

pub struct NewEmail<'a> {
    pub person_id: Option<Uuid>,
    pub recipient: &'a str,
    /// Prefisso delle chiavi Fluent: `<template>-subject`, `<template>-body`.
    pub template: &'a str,
    pub locale: &'a str,
    pub payload: Value,
}

/// Accoda un'email. A una persona deceduta non parte nulla (`None`).
pub async fn enqueue_email(email: NewEmail<'_>) -> laravel::Result<Option<Uuid>> {
    if let Some(person) = email.person_id {
        let deceased = db::table("person")
            .filter(col("id").eq(person) & col("deceased_on").is_not_null())
            .exists()
            .await?;
        if deceased {
            return Ok(None);
        }
    }
    // un indirizzo che rimbalza non riceve nulla; le email facoltative rispettano la scelta
    let recipient = email.recipient;
    let mut skip = db::table("platform.email_suppression")
        .filter(db::raw!("email = lower({recipient})") & col("suppressed").eq(true))
        .exists()
        .await?;
    if let (false, Some(person), Some(category)) = (skip, email.person_id, category(email.template))
    {
        skip = db::table("notification_preference")
            .filter(
                col("person_id").eq(person)
                    & col("category").eq(category)
                    & col("enabled").eq(false),
            )
            .exists()
            .await?;
    }
    if skip {
        return Ok(None);
    }
    let message = create!(Message {
        person_id: email.person_id,
        channel: "email",
        recipient: email.recipient,
        template: email.template,
        locale: email.locale,
        payload: email.payload,
    })
    .await?;
    // parte dopo la conferma della transazione; annullata questa, il job non parte
    crate::jobs::SendMessage {
        tenant: message.tenant_id,
        message_id: message.id,
    }
    .dispatch()
    .await?;
    Ok(Some(message.id))
}

/// La categoria facoltativa di un modello: `None` per le comunicazioni di servizio.
pub fn category(template: &str) -> Option<&'static str> {
    match template {
        "enrollments-digest" => Some("digest"),
        _ => None,
    }
}

/// Accoda un'email facoltativa con il link per disiscriversi dalla sua categoria.
pub async fn enqueue_optional(
    mut email: NewEmail<'_>,
    origin: &str,
) -> laravel::Result<Option<Uuid>> {
    let (Some(person), Some(category)) = (email.person_id, category(email.template)) else {
        return enqueue_email(email).await;
    };
    let token = crate::auth::new_token();
    db::table("unsubscribe_token")
        .insert(values! {
            token_hash: crate::auth::token_hash(&token),
            person_id: person,
            category: category,
        })
        .await?;
    email.payload["secret_unsubscribe"] = json!(format!("{origin}/disiscrizione/{token}"));
    enqueue_email(email).await
}

/// Oggetto e testo di un messaggio dal suo modello e payload (i valori stringa e numerici sono gli
/// argomenti).
pub fn render(template: &str, locale: &str, payload: &Value) -> (String, String) {
    let owned: Vec<(&str, String)> = payload
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| {
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => return None,
            };
            Some((k.strip_prefix(SECRET_PREFIX).unwrap_or(k), text))
        })
        .collect();
    let args: Vec<(&str, &str)> = owned.iter().map(|(k, v)| (*k, v.as_str())).collect();
    (
        i18n::t(locale, &format!("{template}-subject"), &args),
        i18n::t(locale, &format!("{template}-body"), &args),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_numeri_sono_argomenti() {
        let (subject, _) = render(
            "dunning-escalation",
            "it",
            &json!({"count": 3, "list": "- x", "tenant": "Banda"}),
        );
        assert_eq!(subject, "3 rate scadute da seguire · Banda");
    }

    #[test]
    fn i_segreti_sono_argomenti_senza_prefisso() {
        let payload = json!({ "name": "Anna", "tenant": "Polisportiva", "secret_link": "https://x/accesso?token=abc" });
        let (subject, body) = render("auth-magic-link", "it", &payload);
        assert_eq!(subject, "Il tuo link di accesso · Polisportiva");
        assert!(body.contains("Ciao Anna") && body.contains("https://x/accesso?token=abc"));
    }
}
