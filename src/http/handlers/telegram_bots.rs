//! Il bot Telegram dell'ente, al posto di quello della piattaforma.

use laravel::http::{Json, NoContent};
use laravel::prelude::Inject;
use serde::Serialize;

use crate::AppState;
use crate::actions::telegram;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::Valid;
use crate::permissions::ROLE_MANAGE;

// Il permesso è `role.manage`, come per il server di posta: dal bot passano le notifiche di tutti.

#[derive(Serialize, utoipa::ToSchema)]
pub struct TelegramBotSettings {
    /// Il nome del bot dell'ente; assente = le notifiche partono da quello della piattaforma.
    pub username: Option<String>,
    /// La piattaforma ha un suo bot.
    pub platform_bot: bool,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TelegramBotInput {
    /// Il token che dà @BotFather, es. `123456:ABC-DEF…`.
    pub token: String,
}

/// Il bot Telegram dell'ente. Permesso `role.manage`.
#[utoipa::path(get, path = "/telegram-bot", tag = "structure", security(("session" = [])),
    responses((status = 200, body = TelegramBotSettings), (status = 403, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
) -> laravel::Result<Json<TelegramBotSettings>> {
    current.require(ROLE_MANAGE).await?;
    Ok(Json(TelegramBotSettings {
        username: telegram::own_username().await?,
        platform_bot: state.telegram_bot_token.is_some(),
    }))
}

/// Imposta il bot dell'ente, dopo aver chiesto a Telegram il suo nome. Permesso `role.manage`.
#[utoipa::path(put, path = "/telegram-bot", tag = "structure", request_body = TelegramBotInput, security(("session" = [])),
    responses((status = 200, body = TelegramBotSettings),
              (status = 400, body = ErrorBody, description = "`notification.invalid` (con `detail`): token che Telegram non riconosce"),
              (status = 403, body = ErrorBody)))]
pub async fn update(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(input): Valid<TelegramBotInput>,
) -> laravel::Result<Json<TelegramBotSettings>> {
    current.require(ROLE_MANAGE).await?;
    let token = input.token.trim();
    let username = telegram::username(&state, token).await?;
    telegram::save(&state, current.tenant.id, &username, token).await?;
    Ok(Json(TelegramBotSettings {
        username: Some(username),
        platform_bot: state.telegram_bot_token.is_some(),
    }))
}

/// Toglie il bot dell'ente: le notifiche tornano a partire da quello della piattaforma.
/// Permesso `role.manage`.
#[utoipa::path(delete, path = "/telegram-bot", tag = "structure", security(("session" = [])),
    responses((status = 204), (status = 403, body = ErrorBody)))]
pub async fn destroy(current: CurrentAccount) -> laravel::Result<NoContent> {
    current.require(ROLE_MANAGE).await?;
    telegram::remove().await?;
    Ok(NoContent)
}
