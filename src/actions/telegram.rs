//! Le notifiche su Telegram: il bot dell'ente (`telegram_bot`, token cifrato con la chiave
//! dell'ente) o, senza, quello della piattaforma (`TELEGRAM_BOT_TOKEN`). Ogni persona ha i suoi
//! canali (`notification_channel`): l'email accesa salvo scelta contraria, Telegram acceso solo con
//! la verifica della chat privata. Solo avvisi e riepiloghi senza dati degli iscritti.

use laravel::db::{self, col, values};
use laravel::http::client;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, token_hash};
use crate::error::AppError;
use crate::messages::SECRET_PREFIX;
use crate::sql::Fetch as _;
use rand::Rng as _;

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
        .map_err(|_| unavailable())?;
    if !response.successful() {
        return Err(invalid());
    }
    let body: Value = response.json().map_err(|_| unavailable())?;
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
    if own(state).await?.is_some_and(|(_, key)| key == token) {
        return Ok(());
    }
    db::table("notification_channel")
        .filter(col("channel").eq("telegram"))
        .delete()
        .await?;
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
    db::table("notification_channel")
        .filter(col("channel").eq("telegram"))
        .delete()
        .await?;
    db::table("telegram_bot").delete().await?;
    Ok(())
}

fn unavailable() -> AppError {
    AppError::NotificationInvalid("Servizio Telegram non disponibile".into())
}

fn invalid() -> AppError {
    AppError::NotificationInvalid("Verifica la chat privata e il codice Telegram".into())
}

pub fn valid_chat_id(id: &str) -> bool {
    id.parse::<i64>()
        .is_ok_and(|n| n > 0 && n.to_string() == id)
}

fn proof(current: &CurrentAccount, token: &str, chat: &str, code: &str) -> Vec<u8> {
    let claim = format!("{}|{}|{token}|{chat}|{code}", current.id, current.person_id);
    token_hash(&crate::crypto::sign_link(
        current.tenant.id,
        "telegram.confirm",
        &claim,
    ))
}

/// L'utente deve avere aperto una chat privata con il bot. Il codice non contiene dati personali.
pub async fn challenge(
    state: &AppState,
    current: &CurrentAccount,
    chat: &str,
) -> Result<(), AppError> {
    let chat = chat.trim();
    if !valid_chat_id(chat) || crate::mcp::current().is_some() {
        return Err(invalid());
    }
    if crate::guard::hit(&format!("telegram:start:{}", current.id), 600).await? > 4
        || crate::guard::hit(&format!("telegram:chat:{:x?}", token_hash(chat)), 600).await? > 6
    {
        return Err(AppError::TooManyAttempts);
    }
    let token = token(state).await?.ok_or_else(unavailable)?;
    let response = client::post(format!("{}/bot{token}/getChat", base(state)))
        .json(json!({"chat_id":chat}))
        .await
        .map_err(|_| unavailable())?;
    let body: Value = response.json().map_err(|_| unavailable())?;
    if !response.successful()
        || body["ok"] != true
        || body["result"]["type"] != "private"
        || body["result"]["id"]
            .as_i64()
            .map(|id| id.to_string())
            .as_deref()
            != Some(chat)
    {
        return Err(invalid());
    }
    let code = format!("{:08}", rand::rngs::OsRng.gen_range(0..100_000_000u32));
    let hash = proof(current, &token, chat, &code);
    // SQL: una sola verifica aperta per persona, senza sostituire la chat già verificata.
    crate::sql::query("insert into notification_channel(person_id,channel,enabled,challenge_hash,challenge_until)
        values ($1,'telegram',false,$2,(now() at time zone 'utc') + interval '10 minutes')
        on conflict (tenant_id,person_id,channel) do update set challenge_hash=excluded.challenge_hash,
            challenge_until=excluded.challenge_until")
        .bind(current.person_id).bind(hash).exec().await?;
    send(state, &token, chat, &format!("Civica · {code}"))
        .await
        .map_err(|_| unavailable())?;
    Ok(())
}

pub async fn channels(person: Uuid) -> laravel::Result<(bool, bool, Option<String>)> {
    let email = db::table("notification_channel")
        .filter(col("person_id").eq(person) & col("channel").eq("email"))
        .value::<bool>("enabled")
        .await?
        .unwrap_or(true);
    let chat = verified_chat(person).await?;
    Ok((email, chat.is_some(), chat.map(|(chat, _)| chat)))
}

/// Restituisce insieme chat e token per non cambiare bot tra verifica e invio.
pub async fn verified_chat(person: Uuid) -> laravel::Result<Option<(String, String)>> {
    let row: Option<(String,Vec<u8>)> = crate::sql::query("select address,bot_hash from notification_channel
        where person_id=$1 and channel='telegram' and enabled and address is not null and bot_hash is not null")
        .bind(person).optional().await?;
    let Some((chat, hash)) = row else {
        return Ok(None);
    };
    let state = laravel::resolve::<AppState>().await?;
    let bot = token(&state)
        .await
        .map_err(|_| laravel::Error::msg("Bot non disponibile"))?;
    Ok(bot
        .filter(|key| token_hash(key) == hash && valid_chat_id(&chat))
        .map(|key| (chat, key)))
}

pub async fn set_channels(
    current: &CurrentAccount,
    person: Uuid,
    email: bool,
    telegram: bool,
    telegram_id: Option<&str>,
    code: Option<&str>,
) -> Result<(), AppError> {
    let chat = telegram_id.unwrap_or("").trim();
    if telegram {
        if !valid_chat_id(chat) {
            return Err(invalid());
        }
        let existing = verified_chat(person).await?;
        if existing.as_ref().is_none_or(|(address, _)| address != chat) {
            if current.person_id != person || crate::mcp::current().is_some() {
                return Err(invalid());
            }
            let code = code
                .map(str::trim)
                .filter(|c| c.len() == 8 && c.bytes().all(|b| b.is_ascii_digit()))
                .ok_or_else(invalid)?;
            if crate::guard::hit(&format!("telegram:confirm:{}", current.id), 600).await? > 8 {
                return Err(AppError::TooManyAttempts);
            }
            let state = laravel::resolve::<AppState>().await?;
            let bot = token(&state).await?.ok_or_else(unavailable)?;
            let changed = crate::sql::query("update notification_channel set enabled=true,address=$2,
               bot_hash=$3,challenge_hash=null,challenge_until=null,updated_at=(now() at time zone 'utc')
               where person_id=$1 and channel='telegram' and challenge_hash=$4
                 and challenge_until > (now() at time zone 'utc')")
               .bind(person).bind(chat).bind(token_hash(&bot)).bind(proof(current,&bot,chat,code)).exec().await?;
            if changed != 1 {
                return Err(invalid());
            }
        }
    } else {
        db::table("notification_channel")
            .filter(col("person_id").eq(person) & col("channel").eq("telegram"))
            .delete()
            .await?;
    }
    db::table("notification_channel")
        .upsert(
            values! {person_id: person, channel:"email",enabled:email},
            ["tenant_id", "person_id", "channel"],
            values! {enabled:email,updated_at:db::raw!("(now() at time zone 'utc')")},
        )
        .await?;
    Ok(())
}

/// Solo comunicazioni facoltative esplicitamente abilitate. Gli avvisi di sicurezza restano email.
pub fn notification(template: &str, payload: &Value) -> bool {
    matches!(
        template,
        "announcement" | "enrollments-digest" | "data-review"
    ) && payload.as_object().is_some_and(|p| {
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
        .await
        .map_err(|_| laravel::Error::msg("Connessione a Telegram non riuscita"))?;
    let body: Value = response.json().unwrap_or(Value::Null);
    if !response.successful() || body["ok"] != json!(true) {
        return Err(laravel::Error::msg("Invio Telegram non riuscito"));
    }
    Ok(body["result"]["message_id"].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_della_chat() {
        assert!(valid_chat_id("123456789") && !valid_chat_id("-100123"));
        assert!(!valid_chat_id("") && !valid_chat_id("@anna") && !valid_chat_id("-"));
    }

    #[test]
    fn niente_accessi_ne_segreti() {
        assert!(notification(
            "announcement",
            &json!({"secret_unsubscribe": "x"})
        ));
        assert!(!notification("account-email-change", &json!({})));
        assert!(!notification("account-password-changed", &json!({})));
        assert!(!notification("auth-magic-link", &json!({})));
        assert!(!notification("invoice", &json!({"secret_attachment": "x"})));
    }
}
