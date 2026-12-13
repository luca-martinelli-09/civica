//! Verifica in due passaggi degli operatori della console, obbligatoria: preparazione e conferma
//! (sessione `setup`) e secondo passaggio dell'accesso (sessione `challenge`). Le regole dei codici
//! sono quelle degli account (`actions::two_factor`); il segreto si cifra con la chiave della
//! piattaforma, i codici di recupero restano solo come hash nella riga dell'operatore.

use axum_extra::extract::CookieJar;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
pub use crate::actions::data::platform_two_factor::load;
use crate::actions::two_factor::{
    RECOVERY_CODES, matching_step, new_recovery_code, normalize_recovery, now_step, totp,
};
use crate::auth::{Client, OperatorSession};
use crate::crypto;
use crate::error::AppError;
use crate::http::handlers::platform_sessions::{OperatorStage, open_session};

pub(crate) const CONTEXT: &str = "platform.operator.totp";
/// L'emittente mostrato dall'app di autenticazione.
pub(crate) const ISSUER: &str = "Gestionale console";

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
        let used = crate::actions::data::platform_two_factor::use_step(operator_id, step).await?;
        return Ok(used == 1);
    }
    if !recovery {
        return Ok(false);
    }
    let used =
        crate::actions::data::platform_two_factor::use_recovery(operator_id, recovery_hash(code))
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
pub(crate) async fn promote(
    state: &AppState,
    jar: CookieJar,
    client: &Client,
    session: &OperatorSession,
) -> laravel::Result<CookieJar> {
    let ended =
        crate::actions::data::platform_two_factor::end_session(session.id, &session.stage).await?;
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
