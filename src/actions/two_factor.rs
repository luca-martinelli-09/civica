//! Verifica in due passaggi con TOTP (app di autenticazione, RFC 6238) e codici di recupero.
//! Il segreto si salva cifrato con la chiave dell'ente; i codici di recupero solo come hash. Gli
//! handler sono in `two_factor`.

use laravel::db::{self, col, values};
use rand::Rng;
use sha2::{Digest, Sha256};
use totp_rs::{Algorithm, TOTP};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::crypto;
use crate::error::AppError;
use crate::tenancy::Tenant;

pub const CONTEXT: &str = "account.totp";
const STEP_SECONDS: u64 = 30;
pub(crate) const RECOVERY_CODES: usize = 10;
const CHALLENGE_MINUTES: i32 = 5;

pub fn totp(secret: Vec<u8>, issuer: &str, email: &str) -> Result<TOTP, AppError> {
    // l'emittente non può contenere ":" (separatore dell'etichetta otpauth)
    TOTP::new(
        Algorithm::SHA1,
        6,
        1,
        STEP_SECONDS,
        secret,
        Some(issuer.replace(':', " ")),
        email.to_owned(),
    )
    .map_err(|e| AppError::Internal(format!("TOTP: {e}")))
}

pub(crate) fn now_step() -> u64 {
    laravel::now().timestamp().as_second().unsigned_abs() / STEP_SECONDS
}

/// Intervallo del codice, se vale per l'istante attuale (con un intervallo di tolleranza per parte).
pub(crate) fn matching_step(totp: &TOTP, code: &str, now: u64) -> Option<u64> {
    (now - 1..=now + 1).find(|step| totp.generate(step * STEP_SECONDS) == code)
}

pub(crate) fn normalize_recovery(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase()
}

pub(crate) fn new_recovery_code() -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut rng = rand::thread_rng();
    let mut part = || {
        (0..5)
            .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
            .collect::<String>()
    };
    format!("{}-{}", part(), part())
}

pub async fn load(account_id: Uuid) -> laravel::Result<crate::models::Account> {
    crate::models::Account::find_or_fail(account_id).await
}

/// Controlla un codice dell'app (6 cifre) o un codice di recupero, che poi non vale più.
pub async fn check_code(
    state: &AppState,
    tenant: &Tenant,
    account_id: Uuid,
    code: &str,
) -> Result<bool, AppError> {
    let code = code.trim();
    let account = load(account_id).await?;
    if code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()) {
        let Some(secret_enc) = account.totp_secret_enc else {
            return Ok(false);
        };
        let secret = crypto::decrypt(&state.master_key, tenant.id, CONTEXT, &secret_enc).await?;
        let Some(step) = matching_step(
            &totp(secret, &tenant.slug, &account.email)?,
            code,
            now_step(),
        ) else {
            return Ok(false);
        };
        // lo stesso codice (o uno più vecchio) non vale una seconda volta
        let step = step as i64;
        let used = db::table("account")
            .filter(
                col("id").eq(account_id)
                    & (col("totp_last_step").is_null() | col("totp_last_step").lt(step)),
            )
            .update(values! { totp_last_step: step })
            .await?;
        return Ok(used == 1);
    }
    // un codice solo, consumato nella stessa istruzione che lo cerca
    let unused = db::table("recovery_code")
        .select(["id"])
        .filter(
            col("account_id").eq(account_id)
                & col("code_hash").eq(Sha256::digest(normalize_recovery(code).as_bytes()).to_vec())
                & col("used_at").is_null(),
        )
        .limit(1);
    let used = db::table("recovery_code")
        .filter(col("id").eq(unused) & col("used_at").is_null())
        .update(values! { used_at: db::raw!("now()") })
        .await?;
    Ok(used == 1)
}

/// Come `check_code`, per chi è già entrato: al massimo dieci prove in 15 minuti, se no con una
/// sessione rubata si provano tutti i codici.
pub async fn check_own_code(
    state: &AppState,
    current: &CurrentAccount,
    code: &str,
) -> Result<bool, AppError> {
    if crate::guard::hit(&format!("two-factor|{}", current.id), 900).await? > 10 {
        return Err(AppError::TooManyAttempts);
    }
    check_code(state, &current.tenant, current.id, code).await
}

/// Dopo la password giusta: token di 5 minuti per il secondo passaggio.
pub async fn start_challenge(account_id: Uuid) -> Result<String, AppError> {
    let token = new_token();
    let minutes = CHALLENGE_MINUTES;
    db::table("auth_token")
        .insert(values! {
            account_id: account_id,
            purpose: "login_2fa",
            token_hash: token_hash(&token),
            expires_at: db::raw!("now() + make_interval(mins => {minutes}::int)"),
        })
        .await?;
    Ok(token)
}

/// L'account ha un ruolo e l'ente la chiede: non si può disattivare.
pub async fn is_mandatory(current: &CurrentAccount) -> Result<bool, AppError> {
    if !current.tenant.require_staff_2fa {
        return Ok(false);
    }
    Ok(crate::models::RoleAssignment::query()
        .filter(
            crate::models::RoleAssignment::account_id.eq(current.id)
                & db::raw!(
                    "(now() at time zone 'Europe/Rome')::date >= valid_from and (valid_to is null or (now() at time zone 'Europe/Rome')::date <= valid_to)"
                ),
        )
        .exists()
        .await?)
}

/// Nuovi codici di recupero al posto dei precedenti, mostrati una volta sola.
pub async fn replace_recovery_codes(account_id: Uuid) -> Result<Vec<String>, AppError> {
    db::table("recovery_code")
        .filter(col("account_id").eq(account_id))
        .delete()
        .await?;
    let codes: Vec<String> = (0..RECOVERY_CODES).map(|_| new_recovery_code()).collect();
    let rows: Vec<_> = codes
        .iter()
        .map(|code| {
            values! {
                account_id: account_id,
                code_hash: Sha256::digest(normalize_recovery(code).as_bytes()).to_vec(),
            }
        })
        .collect();
    db::table("recovery_code").insert(rows).await?;
    Ok(codes)
}

/// Verifica fresca per le operazioni delicate (importare la configurazione): serve la verifica
/// in due passaggi attiva e un codice valido adesso, non basta la sessione.
pub async fn step_up(
    state: &AppState,
    current: &CurrentAccount,
    code: Option<&str>,
) -> Result<(), AppError> {
    if load(current.id).await?.totp_enabled_at.is_none() {
        return Err(AppError::TwoFactorSetupRequired);
    }
    let code = code.ok_or(AppError::InvalidCode)?;
    if check_own_code(state, current, code).await? {
        Ok(())
    } else {
        Err(AppError::InvalidCode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codice_valido_solo_nell_intervallo_vicino() {
        let totp = totp(vec![7; 20], "ente", "a@example.org").unwrap();
        let now = 1_000_000;
        let code = totp.generate(now * STEP_SECONDS);
        assert_eq!(matching_step(&totp, &code, now), Some(now));
        assert_eq!(matching_step(&totp, &code, now + 1), Some(now));
        assert_eq!(matching_step(&totp, &code, now + 2), None);
    }

    #[test]
    fn codici_di_recupero_leggibili_e_normalizzati() {
        let code = new_recovery_code();
        assert_eq!(code.len(), 11);
        assert_eq!(
            normalize_recovery(&code.to_uppercase().replace('-', " ")),
            normalize_recovery(&code)
        );
    }
}
