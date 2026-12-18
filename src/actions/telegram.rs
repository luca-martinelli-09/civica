//! Le notifiche su Telegram: il bot dell'ente (`telegram_bot`, token cifrato con la chiave
//! dell'ente) o, senza, quello della piattaforma (`TELEGRAM_BOT_TOKEN`). Ogni persona ha i suoi
//! canali (`notification_channel`): l'email accesa salvo scelta contraria, Telegram acceso solo con
//! l'id della sua chat. Su Telegram vanno le stesse comunicazioni del centro notifiche: niente
//! accessi né link segreti.

use laravel::db::{self, col, values};
use laravel::http::client;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::messages::SECRET_PREFIX;

const CONTEXT: &str = "telegram_bot.token";
/// Il testo più lungo che Telegram accetta in un messaggio.
const MAX_CHARS: usize = 4096;

fn base(state: &AppState) -> &str {
    state
        .telegram_api_base
        .as_deref()
        .unwrap_or("https://api.telegram.org")
}

/// Il nome del bot del token (`getMe`); un token che Telegram non riconosce è un errore di chi l'ha scritto.
pub async fn username(state: &AppState, token: &str) -> Result<String, AppError> {
    let invalid = || AppError::NotificationInvalid("Telegram non riconosce questo token".into());
    // un token con caratteri strani cambierebbe l'indirizzo della richiesta
    if token.is_empty()
        || !token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ":_-".contains(c))
    {
        return Err(invalid());
    }
    let response = client::get(format!("{}/bot{token}/getMe", base(state)))
        .await
        .map_err(|e| AppError::NotificationInvalid(format!("Telegram non risponde: {e}")))?;
    if !response.successful() {
        return Err(invalid());
    }
    let body: Value = response
        .json()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    body["result"]["username"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(invalid)
}

/// Il bot dell'ente della transazione: nome e token in chiaro (solo in memoria).
async fn own(state: &AppState) -> Result<Option<(String, String)>, AppError> {
    let row: Option<(Uuid, String, Vec<u8>)> = db::table("telegram_bot")
        .select(["tenant_id", "username", "secret_enc"])
        .first()
        .await?;
    let Some((tenant, username, enc)) = row else {
        return Ok(None);
    };
    let plain = crate::crypto::decrypt(&state.master_key, tenant, CONTEXT, &enc).await?;
    let token = String::from_utf8(plain).map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Some((username, token)))
}

/// Il nome del bot dell'ente, se ne ha uno suo.
pub async fn own_username() -> laravel::Result<Option<String>> {
    db::table("telegram_bot").value("username").await
}

/// Il token del bot che manda le notifiche dell'ente: il suo o quello della piattaforma.
pub async fn token(state: &AppState) -> Result<Option<String>, AppError> {
    Ok(match own(state).await? {
        Some((_, token)) => Some(token),
        None => state.telegram_bot_token.as_deref().map(str::to_owned),
    })
}

/// Salva il bot dell'ente, già provato.
pub async fn save(
    state: &AppState,
    tenant: Uuid,
    username: &str,
    token: &str,
) -> Result<(), AppError> {
    let secret =
        crate::crypto::encrypt(&state.master_key, tenant, CONTEXT, token.as_bytes()).await?;
    db::table("telegram_bot")
        .upsert(
            values! { username: username, secret_enc: secret },
            ["tenant_id"],
            values! { username: db::excluded("username"), secret_enc: db::excluded("secret_enc") },
        )
        .await?;
    Ok(())
}

pub async fn remove() -> laravel::Result<()> {
    db::table("telegram_bot").delete().await?;
    Ok(())
}

/// I canali della persona: email (accesa salvo scelta contraria), Telegram e l'id della sua chat.
pub async fn channels(person: Uuid) -> laravel::Result<(bool, bool, Option<String>)> {
    let rows: Vec<(String, bool, Option<String>)> = db::table("notification_channel")
        .select(["channel", "enabled", "address"])
        .filter(col("person_id").eq(person))
        .get()
        .await?;
    let find = |c: &str| rows.iter().find(|r| r.0 == c);
    Ok((
        find("email").is_none_or(|r| r.1),
        find("telegram").is_some_and(|r| r.1),
        find("telegram").and_then(|r| r.2.clone()),
    ))
}

/// Scrive i canali della persona; un id Telegram dev'essere il numero della chat.
pub async fn set_channels(
    person: Uuid,
    email: bool,
    telegram: bool,
    telegram_id: Option<&str>,
) -> Result<(), AppError> {
    let id = telegram_id.map(str::trim).filter(|s| !s.is_empty());
    if id.is_some_and(|id| !valid_chat_id(id)) {
        return Err(AppError::NotificationInvalid(
            "l'id Telegram è un numero, es. 123456789".into(),
        ));
    }
    if telegram && id.is_none() {
        return Err(AppError::NotificationInvalid(
            "per Telegram serve l'id della persona".into(),
        ));
    }
    for (channel, enabled, address) in [("email", email, None), ("telegram", telegram, id)] {
        db::table("notification_channel")
            .upsert(
                values! { person_id: person, channel: channel, enabled: enabled, address: address },
                ["tenant_id", "person_id", "channel"],
                values! {
                    enabled: db::excluded("enabled"),
                    address: db::excluded("address"),
                    updated_at: db::raw!("(now() at time zone 'utc')"),
                },
            )
            .await?;
    }
    Ok(())
}

pub fn valid_chat_id(id: &str) -> bool {
    let digits = id.strip_prefix('-').unwrap_or(id);
    !digits.is_empty() && digits.len() <= 20 && digits.chars().all(|c| c.is_ascii_digit())
}

/// Le comunicazioni che possono andare anche su Telegram, e che con l'email spenta non partono per
/// email: quelle del centro notifiche, senza accessi, comunicazioni riservate né link segreti.
pub fn notification(template: &str, payload: &Value) -> bool {
    !template.starts_with("auth-")
        && !crate::actions::notifications::PRIVATE_TEMPLATES.contains(&template)
        && payload.as_object().is_none_or(|p| {
            p.keys()
                .all(|k| !k.starts_with(SECRET_PREFIX) || k == "secret_unsubscribe")
        })
}

/// Manda il testo alla chat; restituisce l'id del messaggio di Telegram.
pub async fn send(
    state: &AppState,
    token: &str,
    chat: &str,
    text: &str,
) -> laravel::Result<String> {
    let text: String = text.chars().take(MAX_CHARS).collect();
    let response = client::post(format!("{}/bot{token}/sendMessage", base(state)))
        .json(json!({
            "chat_id": chat,
            "text": text,
            "link_preview_options": {"is_disabled": true},
        }))
        .await?;
    let body: Value = response.json().unwrap_or(Value::Null);
    if !response.successful() || body["ok"] != json!(true) {
        return Err(laravel::Error::msg(format!(
            "Telegram: {}",
            body["description"].as_str().unwrap_or("errore")
        )));
    }
    Ok(body["result"]["message_id"].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_della_chat() {
        assert!(valid_chat_id("123456789") && valid_chat_id("-100123"));
        assert!(!valid_chat_id("") && !valid_chat_id("@anna") && !valid_chat_id("-"));
    }

    #[test]
    fn niente_accessi_ne_segreti() {
        assert!(notification(
            "announcement",
            &json!({"secret_unsubscribe": "x"})
        ));
        assert!(!notification("auth-magic-link", &json!({})));
        assert!(!notification("invoice", &json!({"secret_attachment": "x"})));
    }
}
