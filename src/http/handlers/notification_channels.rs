//! I canali delle notifiche di una persona: email e Telegram, accesi o spenti, con l'id Telegram.
//! Gli accessi, i documenti e i link segreti partono sempre per email.

use laravel::http::{Json, NoContent};
use laravel::prelude::Inject;
use serde::Serialize;

use crate::AppState;
use crate::actions::telegram;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::Valid;
use crate::models::Person;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

#[derive(Serialize, utoipa::ToSchema)]
pub struct NotificationChannels {
    /// Spenta, le comunicazioni che vanno anche su Telegram non partono per email.
    pub email: bool,
    pub telegram: bool,
    /// L'id numerico della chat Telegram della persona.
    pub telegram_id: Option<String>,
    /// Il bot dell'ente che le manda; assente = quello della piattaforma, se c'è.
    pub telegram_bot: Option<String>,
    /// C'è un bot, dell'ente o della piattaforma, che può mandarle.
    pub telegram_available: bool,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NotificationChannelsInput {
    pub email: bool,
    pub telegram: bool,
    /// Obbligatorio con Telegram acceso: es. `123456789`.
    #[serde(default)]
    pub telegram_id: Option<String>,
    /// Codice ricevuto in chat per attivare il collegamento.
    #[serde(default)]
    pub verification_code: Option<String>,
}

/// I canali di una persona, col bot che li servirebbe.
pub(crate) async fn channels_of(
    state: &AppState,
    person: uuid::Uuid,
) -> laravel::Result<NotificationChannels> {
    let (email, on, telegram_id) = telegram::channels(person).await?;
    let own = telegram::own_username().await?;
    Ok(NotificationChannels {
        email,
        telegram: on,
        telegram_id,
        telegram_available: own.is_some() || state.telegram_bot_token.is_some(),
        telegram_bot: own,
    })
}

/// I canali delle notifiche della persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/notification-channels", tag = "persons",
    params(("person" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = NotificationChannels), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    person: Person,
) -> laravel::Result<Json<NotificationChannels>> {
    current.require(PERSON_READ).await?;
    Ok(Json(channels_of(&state, person.id).await?))
}

/// Accende o spegne i canali della persona. Permesso `person.write`.
#[utoipa::path(put, path = "/persons/{person}/notification-channels", tag = "persons",
    params(("person" = Uuid, Path)), request_body = NotificationChannelsInput, security(("session" = [])),
    responses((status = 204),
              (status = 400, body = ErrorBody, description = "`notification.invalid` (con `detail`): id Telegram mancante o non valido"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    person: Person,
    Valid(input): Valid<NotificationChannelsInput>,
) -> laravel::Result<NoContent> {
    current.require(PERSON_WRITE).await?;
    telegram::set_channels(
        &current,
        person.id,
        input.email,
        input.telegram,
        input.telegram_id.as_deref(),
        input.verification_code.as_deref(),
    )
    .await?;
    Ok(NoContent)
}
