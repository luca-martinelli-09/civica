//! Accesso alla console con una passkey: la firma apre subito una sessione `active`, perché la
//! passkey chiede già la verifica dell'operatore sul dispositivo.

use axum::http::{HeaderMap, StatusCode};
use axum_extra::extract::CookieJar;
use laravel::prelude::Inject;
use webauthn_rs::prelude::{DiscoverableAuthentication, PublicKeyCredential};

use crate::AppState;
use crate::actions::data::platform_passkeys as data;
use crate::actions::passkeys::{failed, from_json, verify_login, webauthn};
use crate::auth::Client;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::passkey_logins::LoginFinish;
use crate::http::handlers::platform_sessions::{OperatorStage, open_session};
use crate::http::handlers::platform_two_factor::ISSUER;

/// Fine dell'accesso: la passkey firmata apre la sessione della console.
#[utoipa::path(post, path = "/platform/passkeys/login/finish", tag = "platform", request_body = LoginFinish,
    responses((status = 204, description = "Accesso riuscito"),
              (status = 400, body = ErrorBody, description = "`auth.passkey_failed`: passkey sconosciuta, revocata o firma non valida"),
              (status = 429, body = ErrorBody, description = "`rate_limited`")))]
pub async fn store(
    state: Inject<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    client: Client,
    Valid(req): Valid<LoginFinish>,
) -> laravel::Result<(CookieJar, StatusCode)> {
    let signed: PublicKeyCredential = serde_json::from_value(req.credential)
        .map_err(|e| AppError::RequestInvalid(e.to_string()))?;
    let webauthn = webauthn(&headers, &state, ISSUER)?;
    let authentication: DiscoverableAuthentication = from_json(
        data::consume_challenge(req.ceremony_id, None)
            .await?
            .ok_or(AppError::PasskeyFailed)?,
    )?;
    let (operator_id, credential_id) = webauthn
        .identify_discoverable_authentication(&signed)
        .map_err(failed)?;
    let (passkey_id, credential) = data::find_active(credential_id, operator_id)
        .await?
        .ok_or(AppError::PasskeyFailed)?;
    let credential = verify_login(&webauthn, &signed, authentication, credential)?;
    data::mark_used(passkey_id, credential).await?;
    let jar = open_session(&state, jar, &client, operator_id, OperatorStage::Active).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}
