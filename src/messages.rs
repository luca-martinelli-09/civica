//! Comunicazioni in uscita: ogni messaggio si scrive in `message` (storico della persona) e
//! si accoda un job; il worker lo compone nella lingua del destinatario e lo invia.

use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::i18n;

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
pub async fn enqueue_email(
    conn: &mut PgConnection,
    email: NewEmail<'_>,
) -> Result<Option<Uuid>, sqlx::Error> {
    let deceased: bool = sqlx::query_scalar(
        "select exists (select 1 from person where id = $1 and deceased_on is not null)",
    )
    .bind(email.person_id)
    .fetch_one(&mut *conn)
    .await?;
    if deceased {
        return Ok(None);
    }
    // un indirizzo che rimbalza non riceve nulla; le email facoltative rispettano la scelta
    let skip: bool = sqlx::query_scalar(
        "select exists (select 1 from platform.email_suppression where email = lower($1) and suppressed)
             or exists (select 1 from notification_preference where person_id = $2 and category = $3 and not enabled)",
    )
    .bind(email.recipient)
    .bind(email.person_id)
    .bind(category(email.template))
    .fetch_one(&mut *conn)
    .await?;
    if skip {
        return Ok(None);
    }
    let message_id: Uuid = sqlx::query_scalar(
        "insert into message (person_id, channel, recipient, template, locale, payload)
         values ($1, 'email', $2, $3, $4, $5) returning id",
    )
    .bind(email.person_id)
    .bind(email.recipient)
    .bind(email.template)
    .bind(email.locale)
    .bind(&email.payload)
    .fetch_one(&mut *conn)
    .await?;
    sqlx::query("insert into platform.job (tenant_id, kind, payload) values (app_tenant(), 'send_message', $1)")
        .bind(json!({ "message_id": message_id }))
        .execute(&mut *conn)
        .await?;
    Ok(Some(message_id))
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
    conn: &mut PgConnection,
    mut email: NewEmail<'_>,
    origin: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    let (Some(person), Some(category)) = (email.person_id, category(email.template)) else {
        return enqueue_email(conn, email).await;
    };
    let token = crate::auth::new_token();
    sqlx::query(
        "insert into unsubscribe_token (token_hash, person_id, category) values ($1, $2, $3)",
    )
    .bind(crate::auth::token_hash(&token))
    .bind(person)
    .bind(category)
    .execute(&mut *conn)
    .await?;
    email.payload["secret_unsubscribe"] = json!(format!("{origin}/disiscrizione/{token}"));
    enqueue_email(conn, email).await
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
