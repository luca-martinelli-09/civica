//! Accesso degli operatori della piattaforma alla console (cookie `psid`, solo su `/api/platform`).
//! La password apre una sessione ristretta: `setup` se l'operatore non ha ancora la verifica in due
//! passaggi (può solo attivarla), `challenge` se ce l'ha (deve dare il codice). Solo dopo la sessione
//! è `active` (`platform_two_factor`).

use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use laravel::http::Json;
use laravel::prelude::Inject;
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{Client, OPERATOR_COOKIE as COOKIE, OperatorSession, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;

/// Tentativi di accesso per email di operatore in 15 minuti.
const OPERATOR_ATTEMPTS: i32 = 10;
const OPERATOR_WINDOW_SECS: i32 = 900;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OperatorStage {
    /// Deve attivare la verifica in due passaggi: può solo prepararla e confermarla.
    Setup,
    /// Deve dare il codice dell'app o un codice di recupero.
    Challenge,
    Active,
}

impl OperatorStage {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Challenge => "challenge",
            Self::Active => "active",
        }
    }

    /// Durata della sessione: 8 ore, pochi minuti per i passaggi della verifica.
    fn minutes(self) -> i64 {
        match self {
            Self::Setup => 15,
            Self::Challenge => 5,
            Self::Active => 8 * 60,
        }
    }
}

/// Un codice provato da chi ha già dato la password dell'operatore; troppi sono un errore.
pub(crate) async fn count_attempt(email: &str) -> Result<(), AppError> {
    // un operatore apre ogni ente: pochi tentativi per email, oltre al limite per IP (guard.rs)
    let key = format!("operator-code|{}", email.trim().to_lowercase());
    count(&key, OPERATOR_ATTEMPTS).await
}

/// Una password provata: pochi tentativi per email da un indirizzo; per la sola email un tetto più
/// alto, o chiunque chiuderebbe fuori l'operatore sbagliando apposta.
async fn count_login(email: &str, ip: Option<&str>) -> Result<(), AppError> {
    let email = email.trim().to_lowercase();
    let from = format!("operator-login|{email}|{}", ip.unwrap_or_default());
    count(&from, OPERATOR_ATTEMPTS).await?;
    count(&format!("operator-login|{email}"), 10 * OPERATOR_ATTEMPTS).await
}

async fn count(key: &str, most: i32) -> Result<(), AppError> {
    if crate::guard::hit(key, OPERATOR_WINDOW_SECS).await? > most {
        return Err(AppError::TooManyAttempts);
    }
    Ok(())
}

/// Una nuova sessione della console nello stadio dato, col suo cookie. La sessione `active` segna
/// l'ultimo accesso dell'operatore.
pub(crate) async fn open_session(
    state: &AppState,
    jar: CookieJar,
    client: &Client,
    operator_id: Uuid,
    stage: OperatorStage,
) -> laravel::Result<CookieJar> {
    let token = new_token();
    let minutes = stage.minutes();
    crate::actions::data::platform_sessions::insert_session(
        operator_id,
        token_hash(&token),
        stage.as_str(),
        minutes,
        client.ip.as_deref(),
        client.user_agent.as_deref(),
    )
    .await?;
    if stage == OperatorStage::Active {
        crate::actions::data::platform_sessions::touch_last_login(operator_id).await?;
    }
    let cookie = Cookie::build((COOKIE, token))
        .http_only(true)
        .secure(state.secure_cookies)
        .same_site(SameSite::Strict)
        .path("/api/platform")
        .max_age(time::Duration::minutes(minutes))
        .build();
    Ok(jar.add(cookie))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OperatorLogin {
    #[validate(max_length(254).message("auth.email_too_long"))]
    pub email: String,
    #[validate(max_length(1024).message("auth.invalid_credentials"))]
    pub password: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OperatorMe {
    pub name: String,
    /// Solo con `active` la console si apre; prima i passaggi della verifica in due passaggi.
    pub stage: OperatorStage,
    /// La verifica in due passaggi è richiesta (`OPERATOR_2FA`); spenta, la console lo segnala.
    pub two_factor: bool,
}

/// Accesso di un operatore della piattaforma: la password giusta apre una sessione ristretta
/// (`setup` o `challenge`), da completare con la verifica in due passaggi; con `OPERATOR_2FA=false`
/// la sessione è subito `active` e il registro lo annota (`session.login_without_2fa`).
#[utoipa::path(post, path = "/platform/login", tag = "platform", request_body = OperatorLogin,
    responses((status = 200, body = OperatorMe), (status = 401, body = ErrorBody),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn store(
    state: Inject<AppState>,
    jar: CookieJar,
    client: Client,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(l): Valid<OperatorLogin>,
) -> laravel::Result<(CookieJar, Json<OperatorMe>)> {
    // fuori dall'ASCII il minuscolo del database e quello del conto dei tentativi non coincidono
    if !l.email.is_ascii() {
        return Err(AppError::InvalidCredentials.into());
    }
    count_login(&l.email, client.ip.as_deref()).await?;
    let email = &l.email;
    // un invitato non ha ancora la password: per lui l'accesso fallisce come per un'email sconosciuta
    let row = crate::actions::data::platform_sessions::active_operator(email).await?;
    let hash = row.as_ref().and_then(|(_, _, hash, _)| hash.as_deref());
    let checked = crate::auth::check_password(&l.password, hash).await;
    let old_hash = hash.map(str::to_owned).unwrap_or_default();
    let Some((id, name, _, two_factor)) =
        row.filter(|(_, _, hash, _)| hash.is_some() && checked != crate::auth::Checked::Wrong)
    else {
        return Err(AppError::InvalidCredentials.into());
    };
    if checked == crate::auth::Checked::Rehash {
        crate::actions::data::platform_sessions::set_password_hash(
            id,
            &old_hash,
            crate::auth::hash_password(&l.password).await?,
        )
        .await?;
    }
    let stage = if !state.operator_two_factor {
        OperatorStage::Active
    } else if two_factor {
        OperatorStage::Challenge
    } else {
        OperatorStage::Setup
    };
    let jar = open_session(&state, jar, &client, id, stage).await?;
    if !state.operator_two_factor {
        crate::actions::console::record_as(
            id,
            client.ip.as_deref(),
            "session.login_without_2fa",
            None,
            serde_json::json!({}),
        )
        .await?;
    }
    Ok((
        jar,
        Json(OperatorMe {
            name,
            stage,
            two_factor: state.operator_two_factor,
        }),
    ))
}

/// L'operatore della sessione, con lo stadio della verifica in due passaggi.
#[utoipa::path(get, path = "/platform/me", tag = "platform",
    responses((status = 200, body = OperatorMe), (status = 401, body = ErrorBody)))]
pub async fn show(state: Inject<AppState>, session: OperatorSession) -> Json<OperatorMe> {
    let stage = match session.stage.as_str() {
        "active" => OperatorStage::Active,
        "challenge" => OperatorStage::Challenge,
        _ => OperatorStage::Setup,
    };
    Json(OperatorMe {
        name: session.name,
        stage,
        two_factor: state.operator_two_factor,
    })
}

/// Esce dalla console.
#[utoipa::path(post, path = "/platform/logout", tag = "platform", responses((status = 204)))]
pub async fn destroy(jar: CookieJar) -> laravel::Result<(CookieJar, StatusCode)> {
    if let Some(c) = jar.get(COOKIE) {
        crate::actions::data::platform_sessions::delete_session(token_hash(c.value())).await?;
    }
    Ok((
        jar.remove(Cookie::build(COOKIE).path("/api/platform")),
        StatusCode::NO_CONTENT,
    ))
}
