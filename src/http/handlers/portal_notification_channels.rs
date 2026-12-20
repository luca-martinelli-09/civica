//! I canali delle notifiche di chi accede: li sceglie da sé nell'area riservata.

use laravel::http::{Json, NoContent};
use laravel::prelude::Inject;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::Valid;
use crate::http::handlers::notification_channels::{
    NotificationChannels, NotificationChannelsInput, channels_of,
};

/// I canali delle notifiche di chi accede. Basta l'accesso.
#[utoipa::path(get, path = "/portal/notification-channels", tag = "portal", security(("session" = [])),
    responses((status = 200, body = NotificationChannels)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
) -> laravel::Result<Json<NotificationChannels>> {
    Ok(Json(channels_of(&state, current.person_id).await?))
}

/// Accende o spegne i canali di chi accede. Basta l'accesso.
#[utoipa::path(put, path = "/portal/notification-channels", tag = "portal", request_body = NotificationChannelsInput,
    security(("session" = [])),
    responses((status = 204),
              (status = 400, body = ErrorBody, description = "`notification.invalid` (con `detail`): id Telegram mancante o non valido")))]
pub async fn update(
    current: CurrentAccount,
    Valid(input): Valid<NotificationChannelsInput>,
) -> laravel::Result<NoContent> {
    crate::actions::telegram::set_channels(
        &current,
        current.person_id,
        input.email,
        input.telegram,
        input.telegram_id.as_deref(),
        input.verification_code.as_deref(),
    )
    .await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TelegramChallenge {
    pub telegram_id: String,
}

/// Invia alla chat privata il codice per confermare il collegamento entro dieci minuti.
#[utoipa::path(post, path = "/portal/notification-channels/verification", tag = "portal", request_body = TelegramChallenge,
    security(("session" = [])), responses((status = 204),(status=400,body=ErrorBody),(status=429,body=ErrorBody)))]
pub async fn verify(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(input): Valid<TelegramChallenge>,
) -> laravel::Result<NoContent> {
    crate::actions::telegram::challenge(&state, &current, &input.telegram_id).await?;
    Ok(NoContent)
}
