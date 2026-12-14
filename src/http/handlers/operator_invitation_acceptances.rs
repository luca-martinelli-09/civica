//! L'accettazione dell'invito di un operatore: sceglie la password e apre la sessione che attiva
//! la verifica in due passaggi.

use crate::http::Valid;
use axum_extra::extract::CookieJar;
use laravel::http::Json;
use laravel::prelude::Inject;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::console::record_as;
use crate::auth::{Client, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_operators::MIN_PASSWORD;
use crate::http::handlers::platform_sessions::{OperatorMe, OperatorStage, open_session};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OperatorInvitationAccept {
    /// Il token del link dell'invito.
    pub token: String,
    /// Almeno 12 caratteri.
    pub password: String,
}

/// Accetta l'invito scegliendo la password (link valido una volta, 48 ore): si apre la sessione
/// che attiva la verifica in due passaggi.
#[utoipa::path(post, path = "/platform/invitation/acceptance", tag = "platform",
    request_body = OperatorInvitationAccept,
    responses((status = 200, body = OperatorMe),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`, `auth.password_too_short`"),
              (status = 429, body = ErrorBody, description = "`rate_limited`")))]
pub async fn store(
    state: Inject<AppState>,
    jar: CookieJar,
    client: Client,
    Valid(a): Valid<OperatorInvitationAccept>,
) -> laravel::Result<(CookieJar, Json<OperatorMe>)> {
    if a.password.len() > crate::actions::accounts::MAX_PASSWORD_BYTES {
        return Err(AppError::PasswordTooLong.into());
    }
    let count = a.password.chars().count();
    if !(MIN_PASSWORD..=200).contains(&count) {
        return Err(AppError::PasswordTooShort.into());
    }
    let hash = crate::auth::hash_password(&a.password).await?;
    let (id, name) = crate::sql::savepoint(async || -> Result<(Uuid, String), AppError> {
        let id =
            crate::actions::data::platform_operators::consume_invite(token_hash(a.token.trim()))
                .await?
                .ok_or(AppError::TokenInvalid)?;
        let name = crate::actions::data::platform_operators::set_first_password(id, &hash)
            .await?
            .ok_or(AppError::TokenInvalid)?;
        record_as(
            id,
            client.ip.as_deref(),
            "operator.accept",
            Some(("operator", id)),
            json!({}),
        )
        .await?;
        Ok((id, name))
    })
    .await?;
    // con `OPERATOR_2FA=false` l'invitato entra subito, come all'accesso
    let stage = if state.operator_two_factor {
        OperatorStage::Setup
    } else {
        OperatorStage::Active
    };
    let jar = open_session(&state, jar, &client, id, stage).await?;
    Ok((
        jar,
        Json(OperatorMe {
            name,
            stage,
            two_factor: state.operator_two_factor,
        }),
    ))
}
