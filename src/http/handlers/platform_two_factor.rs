//! Verifica in due passaggi degli operatori della console, obbligatoria: preparazione e conferma
//! (sessione `setup`) e secondo passaggio dell'accesso (sessione `challenge`). Le regole dei codici
//! sono quelle degli account (`actions::two_factor`); il segreto si cifra con la chiave della
//! piattaforma, i codici di recupero restano solo come hash nella riga dell'operatore.

use crate::http::Valid;
use axum_extra::extract::CookieJar;
use laravel::db::{self, col, values};
use laravel::http::Json;
use laravel::prelude::Inject;
use sha2::{Digest, Sha256};
use totp_rs::Secret;
use uuid::Uuid;

use crate::AppState;
use crate::actions::two_factor::{
    RECOVERY_CODES, matching_step, new_recovery_code, normalize_recovery, now_step, totp,
};
use crate::auth::{Client, OperatorSession};
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_sessions::{
    OperatorMe, OperatorStage, count_attempt, open_session,
};
use crate::http::handlers::two_factor::{CodeRequest, RecoveryCodes, TwoFactorSetup};
use crate::sql::Fetch as _;

const CONTEXT: &str = "platform.operator.totp";
/// L'emittente mostrato dall'app di autenticazione.
const ISSUER: &str = "Gestionale console";

/// Segreto cifrato e conferma dell'operatore.
pub(crate) async fn load(operator_id: Uuid) -> laravel::Result<(Option<Vec<u8>>, bool)> {
    Ok(db::table("platform.operator")
        .select((
            "totp_secret_enc",
            db::raw!("totp_confirmed_at is not null").alias("confirmed"),
        ))
        .filter(col("id").eq(operator_id))
        .first::<(Option<Vec<u8>>, bool)>()
        .await?
        .ok_or(AppError::Unauthenticated)?)
}

fn recovery_hash(code: &str) -> String {
    Sha256::digest(normalize_recovery(code).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Un codice dell'app (6 cifre, non più vecchio dell'ultimo usato) o, se ammesso, un codice di
/// recupero, che poi non vale più.
pub(crate) async fn check_code(
    state: &AppState,
    session: (Uuid, &str),
    secret_enc: &[u8],
    code: &str,
    recovery: bool,
) -> Result<bool, AppError> {
    let (operator_id, email) = session;
    let code = code.trim();
    if code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()) {
        let secret = crypto::decrypt_platform(&state.master_key, CONTEXT, operator_id, secret_enc)?;
        let Some(step) = matching_step(&totp(secret, ISSUER, email)?, code, now_step()) else {
            return Ok(false);
        };
        let step = step as i64;
        let used = db::table("platform.operator")
            .filter(
                col("id").eq(operator_id)
                    & (col("totp_last_step").is_null() | col("totp_last_step").lt(step)),
            )
            .update(values! { totp_last_step: step })
            .await?;
        return Ok(used == 1);
    }
    if !recovery {
        return Ok(false);
    }
    // SQL: il codice esce dall'array `jsonb` nella stessa istruzione che lo cerca
    let used = crate::sql::query(
        "update platform.operator set recovery_code_hashes = recovery_code_hashes - $2
         where id = $1 and jsonb_exists(recovery_code_hashes, $2)",
    )
    .bind(operator_id)
    .bind(recovery_hash(code))
    .exec()
    .await?;
    Ok(used == 1)
}

/// Nuovi codici di recupero e i loro hash.
pub(crate) fn new_codes() -> (Vec<String>, Vec<String>) {
    let codes: Vec<String> = (0..RECOVERY_CODES).map(|_| new_recovery_code()).collect();
    let hashes = codes.iter().map(|c| recovery_hash(c)).collect();
    (codes, hashes)
}

/// La sessione ristretta lascia il posto a una sessione `active`: la consuma chi la toglie per primo.
async fn promote(
    state: &AppState,
    jar: CookieJar,
    client: &Client,
    session: &OperatorSession,
) -> laravel::Result<CookieJar> {
    let ended = db::table("platform.operator_session")
        .filter(col("id").eq(session.id) & col("stage").eq(session.stage.as_str()))
        .delete()
        .await?;
    if ended != 1 {
        return Err(AppError::TokenInvalid.into());
    }
    open_session(
        state,
        jar,
        client,
        session.operator_id,
        OperatorStage::Active,
    )
    .await
}

/// Il segreto da registrare nell'app (sessione `setup`): lo stesso finché non è confermato.
#[utoipa::path(get, path = "/platform/2fa/setup", tag = "platform",
    responses((status = 200, body = TwoFactorSetup), (status = 401, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`auth.two_factor_already_enabled`")))]
pub async fn setup(
    state: Inject<AppState>,
    session: OperatorSession,
) -> laravel::Result<Json<TwoFactorSetup>> {
    let (secret_enc, confirmed) = load(session.operator_id).await?;
    if confirmed || session.stage != OperatorStage::Setup.as_str() {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
    }
    let secret = match secret_enc {
        Some(enc) => {
            crypto::decrypt_platform(&state.master_key, CONTEXT, session.operator_id, &enc)?
        }
        None => {
            let secret = Secret::generate_secret()
                .to_bytes()
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let enc =
                crypto::encrypt_platform(&state.master_key, CONTEXT, session.operator_id, &secret);
            db::table("platform.operator")
                .filter(col("id").eq(session.operator_id) & col("totp_confirmed_at").is_null())
                .update(values! { totp_secret_enc: enc, totp_last_step: None::<i64> })
                .await?;
            secret
        }
    };
    let totp = totp(secret, ISSUER, &session.email)?;
    let otpauth_url = totp.get_url();
    let qr_svg = qrcode::QrCode::new(otpauth_url.as_bytes())
        .map_err(|e| AppError::Internal(e.to_string()))?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(200, 200)
        .build();
    Ok(Json(TwoFactorSetup {
        secret: totp.get_secret_base32(),
        otpauth_url,
        qr_svg,
    }))
}

/// Conferma la verifica col primo codice dell'app: la sessione diventa `active` e restituisce i
/// codici di recupero, mostrati una volta sola.
#[utoipa::path(post, path = "/platform/2fa/confirm", tag = "platform", request_body = CodeRequest,
    responses((status = 200, body = RecoveryCodes), (status = 401, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`"),
              (status = 409, body = ErrorBody, description = "`auth.two_factor_already_enabled`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn confirm(
    state: Inject<AppState>,
    jar: CookieJar,
    client: Client,
    session: OperatorSession,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<(CookieJar, Json<RecoveryCodes>)> {
    let (secret_enc, confirmed) = load(session.operator_id).await?;
    if confirmed || session.stage != OperatorStage::Setup.as_str() {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
    }
    count_attempt(&session.email).await?;
    let Some(secret_enc) = secret_enc else {
        return Err(AppError::InvalidCode.into());
    };
    if !check_code(
        &state,
        (session.operator_id, &session.email),
        &secret_enc,
        &req.code,
        false,
    )
    .await?
    {
        return Err(AppError::InvalidCode.into());
    }
    let (codes, hashes) = new_codes();
    // SQL: conferma condizionata (una volta sola) con l'ora del database e array jsonb
    let set = crate::sql::query(
        "update platform.operator
         set totp_confirmed_at = (now() at time zone 'utc'), recovery_code_hashes = $2
         where id = $1 and totp_confirmed_at is null",
    )
    .bind(session.operator_id)
    .bind(crate::sql::Jsonb(&hashes))
    .exec()
    .await?;
    if set != 1 {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
    }
    let jar = promote(&state, jar, &client, &session).await?;
    Ok((
        jar,
        Json(RecoveryCodes {
            recovery_codes: codes,
        }),
    ))
}

/// Secondo passaggio dell'accesso (sessione `challenge`): con il codice dell'app o un codice di
/// recupero la sessione diventa `active`.
#[utoipa::path(post, path = "/platform/2fa/verify", tag = "platform", request_body = CodeRequest,
    responses((status = 200, body = OperatorMe), (status = 401, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`, `auth.token_invalid`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn verify(
    state: Inject<AppState>,
    jar: CookieJar,
    client: Client,
    session: OperatorSession,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<(CookieJar, Json<OperatorMe>)> {
    if session.stage != OperatorStage::Challenge.as_str() {
        return Err(AppError::TokenInvalid.into());
    }
    count_attempt(&session.email).await?;
    let (Some(secret_enc), true) = load(session.operator_id).await? else {
        return Err(AppError::TokenInvalid.into());
    };
    if !check_code(
        &state,
        (session.operator_id, &session.email),
        &secret_enc,
        &req.code,
        true,
    )
    .await?
    {
        return Err(AppError::InvalidCode.into());
    }
    let jar = promote(&state, jar, &client, &session).await?;
    Ok((
        jar,
        Json(OperatorMe {
            name: session.name.clone(),
            stage: OperatorStage::Active,
        }),
    ))
}
