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
    /// Da dove nasce (`booking`, `enrollment`, `fiscal_document`, `estimate`), per il registro.
    pub source: Option<(&'static str, Uuid)>,
}

/// Il payload senza i segreti (link con token, allegati).
pub fn without_secrets(payload: &Value) -> Value {
    Value::Object(
        payload
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| !k.starts_with(SECRET_PREFIX))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    )
}

/// Perché un'email non può partire: persona deceduta, indirizzo che rimbalza, categoria spenta.
async fn skip_reason(email: &NewEmail<'_>) -> laravel::Result<Option<&'static str>> {
    if let Some(person) = email.person_id {
        let deceased = db::table("person")
            .filter(col("id").eq(person) & col("deceased_on").is_not_null())
            .exists()
            .await?;
        if deceased {
            return Ok(Some("deceased"));
        }
    }
    let recipient = email.recipient;
    let suppressed = db::table("platform.email_suppression")
        .filter(db::raw!("email = lower({recipient})") & col("suppressed").eq(true))
        .exists()
        .await?;
    if suppressed {
        return Ok(Some("suppressed"));
    }
    if let (Some(person), Some(category)) = (email.person_id, category(email.template)) {
        let off = db::table("notification_preference")
            .filter(
                col("person_id").eq(person)
                    & col("category").eq(category)
                    & col("enabled").eq(false),
            )
            .exists()
            .await?;
        if off {
            return Ok(Some("opt_out"));
        }
    }
    Ok(None)
}

/// Accoda un'email. Se non può partire (persona deceduta, indirizzo sospeso, comunicazione
/// facoltativa spenta) resta nel registro come `skipped`, senza segreti, e il risultato è `None`.
pub async fn enqueue_email(email: NewEmail<'_>) -> laravel::Result<Option<Uuid>> {
    let (id, queued) = enqueue_logged(email).await?;
    Ok(queued.then_some(id))
}

/// Come `enqueue_email`, col messaggio scritto anche se non parte (`false`).
pub async fn enqueue_logged(email: NewEmail<'_>) -> laravel::Result<(Uuid, bool)> {
    let skip = skip_reason(&email).await?;
    // la stessa comunicazione su Telegram, se la persona l'ha acceso: anche con l'indirizzo sospeso
    let telegram = match (email.person_id, skip) {
        (Some(person), None | Some("suppressed"))
            if crate::actions::telegram::notification(email.template, &email.payload) =>
        {
            Some(crate::actions::telegram::channels(person).await?)
        }
        _ => None,
    };
    // l'email spenta dalla persona: solo per le comunicazioni che Telegram può portare
    let skip = match (skip, &telegram) {
        (None, Some((false, _, _))) => Some("opt_out"),
        (skip, _) => skip,
    };
    if let Some((_, true, Some(chat))) = &telegram {
        enqueue_telegram(&email, chat).await?;
    }
    // l'oggetto di sistema, finché il worker non scrive quello composto col modello dell'ente
    let subject = render(
        email.template,
        email.locale,
        &without_secrets(&email.payload),
    )
    .0;
    let (payload, status) = match skip {
        Some(_) => (without_secrets(&email.payload), "skipped"),
        None => (email.payload, "queued"),
    };
    let (source_type, source_id) = (email.source.map(|s| s.0), email.source.map(|s| s.1));
    let message = create!(Message {
        person_id: email.person_id,
        channel: "email",
        recipient: email.recipient,
        template: email.template,
        locale: email.locale,
        subject: subject,
        payload: payload,
        status: status,
        skip_reason: skip,
        source_type: source_type,
        source_id: source_id,
    })
    .await?;
    if skip.is_some() {
        return Ok((message.id, false));
    }
    // parte dopo la conferma della transazione; annullata questa, il job non parte
    crate::jobs::SendMessage {
        tenant: message.tenant_id,
        message_id: message.id,
    }
    .dispatch()
    .await?;
    Ok((message.id, true))
}

/// La copia su Telegram di una comunicazione, se c'è un bot che la può mandare.
async fn enqueue_telegram(email: &NewEmail<'_>, chat: &str) -> laravel::Result<()> {
    let state = laravel::resolve::<crate::AppState>().await?;
    let bot = crate::actions::telegram::token(&state)
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    if bot.is_none() {
        return Ok(());
    }
    let subject = render(
        email.template,
        email.locale,
        &without_secrets(&email.payload),
    )
    .0;
    let (source_type, source_id) = (email.source.map(|s| s.0), email.source.map(|s| s.1));
    let message = create!(Message {
        person_id: email.person_id,
        channel: "telegram",
        recipient: chat,
        template: email.template,
        locale: email.locale,
        subject: subject,
        payload: email.payload.clone(),
        status: "queued",
        source_type: source_type,
        source_id: source_id,
    })
    .await?;
    crate::jobs::SendMessage {
        tenant: message.tenant_id,
        message_id: message.id,
    }
    .dispatch()
    .await?;
    Ok(())
}

/// La categoria facoltativa di un modello: `None` per le comunicazioni di servizio.
pub fn category(template: &str) -> Option<&'static str> {
    match template {
        "enrollments-digest" => Some("digest"),
        "announcement" => Some("news"),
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
