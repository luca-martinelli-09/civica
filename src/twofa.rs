//! Verifica in due passaggi con TOTP (app di autenticazione, RFC 6238) e codici di recupero.
//! Il segreto si salva cifrato con la chiave dell'ente; i codici di recupero solo come hash.

use crate::sql::Fetch as _;
use laravel::db::{self, col, values};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::State;
use axum::Json;
use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use totp_rs::{Algorithm, Secret, TOTP};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::tenancy::Tenant;

const CONTEXT: &str = "account.totp";
const STEP_SECONDS: u64 = 30;
const RECOVERY_CODES: usize = 10;
const CHALLENGE_MINUTES: i32 = 5;
const MAX_FAILURES: u64 = 5;

fn totp(secret: Vec<u8>, issuer: &str, email: &str) -> Result<TOTP, AppError> {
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

fn now_step() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("orologio dopo il 1970")
        .as_secs()
        / STEP_SECONDS
}

/// Intervallo del codice, se vale per l'istante attuale (con un intervallo di tolleranza per parte).
fn matching_step(totp: &TOTP, code: &str, now: u64) -> Option<u64> {
    (now - 1..=now + 1).find(|step| totp.generate(step * STEP_SECONDS) == code)
}

fn normalize_recovery(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase()
}

fn new_recovery_code() -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut rng = rand::thread_rng();
    let mut part = || {
        (0..5)
            .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
            .collect::<String>()
    };
    format!("{}-{}", part(), part())
}

async fn load(account_id: Uuid) -> laravel::Result<crate::models::Account> {
    crate::models::Account::find_or_fail(account_id).await
}

/// Controlla un codice dell'app (6 cifre) o un codice di recupero, che poi non vale più.
async fn check_code(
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
        .filter(col("id").eq(unused))
        .update(values! { used_at: db::raw!("now()") })
        .await?;
    Ok(used == 1)
}

/// Dopo la password giusta: token di 5 minuti per il secondo passaggio.
pub(crate) async fn start_challenge(account_id: Uuid) -> Result<String, AppError> {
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

#[derive(Serialize, utoipa::ToSchema)]
pub struct TwoFactorStatus {
    pub enabled: bool,
    /// L'account ha un ruolo e l'ente la chiede: non si può disattivare.
    pub mandatory: bool,
    pub recovery_codes_left: i64,
}

/// Stato della verifica in due passaggi dell'account.
#[utoipa::path(get, path = "/auth/2fa", tag = "2fa", security(("session" = [])),
    responses((status = 200, body = TwoFactorStatus)))]
pub async fn status(current: CurrentAccount) -> Result<Json<TwoFactorStatus>, AppError> {
    let account = load(current.id).await?;
    let left = db::table("recovery_code")
        .filter(col("account_id").eq(current.id) & col("used_at").is_null())
        .count()
        .await?;
    let mandatory = is_mandatory(&current).await?;
    Ok(Json(TwoFactorStatus {
        enabled: account.totp_enabled_at.is_some(),
        mandatory,
        recovery_codes_left: left as i64,
    }))
}

async fn is_mandatory(current: &CurrentAccount) -> Result<bool, AppError> {
    if !current.tenant.require_staff_2fa {
        return Ok(false);
    }
    Ok(crate::models::RoleAssignment::query()
        .filter(
            crate::models::RoleAssignment::account_id.eq(current.id)
                & db::raw!(
                    "current_date >= valid_from and (valid_to is null or current_date <= valid_to)"
                ),
        )
        .exists()
        .await?)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TwoFactorSetup {
    /// Segreto in base32, da inserire a mano se il codice QR non si può leggere.
    pub secret: String,
    pub otpauth_url: String,
    /// Codice QR in SVG dell'indirizzo `otpauth://`.
    pub qr_svg: String,
}

/// Prepara un nuovo segreto (non ancora attivo: serve `/auth/2fa/enable` con un codice dell'app).
#[utoipa::path(post, path = "/auth/2fa/setup", tag = "2fa", security(("session" = [])),
    responses((status = 200, body = TwoFactorSetup),
              (status = 409, body = ErrorBody, description = "`auth.two_factor_already_enabled`")))]
pub async fn setup(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<TwoFactorSetup>, AppError> {
    let account = load(current.id).await?;
    if account.totp_enabled_at.is_some() {
        return Err(AppError::TwoFactorAlreadyEnabled);
    }
    let secret = Secret::generate_secret()
        .to_bytes()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let encrypted = crypto::encrypt(&state.master_key, current.tenant.id, CONTEXT, &secret).await?;
    db::table("account")
        .filter(col("id").eq(current.id))
        .update(values! { totp_secret_enc: encrypted, totp_last_step: None::<i64> })
        .await?;
    let totp = totp(secret, &current.tenant.slug, &account.email)?;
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CodeRequest {
    /// Codice di 6 cifre dell'app, oppure un codice di recupero.
    pub code: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RecoveryCodes {
    /// Mostrati una sola volta: ognuno vale per un accesso se si perde il telefono.
    pub recovery_codes: Vec<String>,
}

/// Attiva la verifica con il primo codice dell'app; restituisce i codici di recupero.
#[utoipa::path(post, path = "/auth/2fa/enable", tag = "2fa", request_body = CodeRequest, security(("session" = [])),
    responses((status = 200, body = RecoveryCodes),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`"),
              (status = 409, body = ErrorBody, description = "`auth.two_factor_already_enabled`")))]
pub async fn enable(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(req): Json<CodeRequest>,
) -> Result<Json<RecoveryCodes>, AppError> {
    if load(current.id).await?.totp_enabled_at.is_some() {
        return Err(AppError::TwoFactorAlreadyEnabled);
    }
    // solo un codice dell'app: i codici di recupero non esistono ancora
    if req.code.trim().len() != 6
        || !check_code(&state, &current.tenant, current.id, &req.code).await?
    {
        return Err(AppError::InvalidCode);
    }
    db::table("account")
        .filter(col("id").eq(current.id))
        .update(values! { totp_enabled_at: db::raw!("now()") })
        .await?;
    let codes = replace_recovery_codes(current.id).await?;
    Ok(Json(RecoveryCodes {
        recovery_codes: codes,
    }))
}

async fn replace_recovery_codes(account_id: Uuid) -> Result<Vec<String>, AppError> {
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

/// Nuovi codici di recupero (i precedenti smettono di valere); serve un codice valido.
#[utoipa::path(post, path = "/auth/2fa/recovery-codes", tag = "2fa", request_body = CodeRequest, security(("session" = [])),
    responses((status = 200, body = RecoveryCodes),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`")))]
pub async fn regenerate_recovery_codes(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(req): Json<CodeRequest>,
) -> Result<Json<RecoveryCodes>, AppError> {
    if load(current.id).await?.totp_enabled_at.is_none()
        || !check_code(&state, &current.tenant, current.id, &req.code).await?
    {
        return Err(AppError::InvalidCode);
    }
    let codes = replace_recovery_codes(current.id).await?;
    Ok(Json(RecoveryCodes {
        recovery_codes: codes,
    }))
}

/// Disattiva la verifica (non per chi ha un ruolo, se l'ente la chiede); serve un codice valido.
#[utoipa::path(post, path = "/auth/2fa/disable", tag = "2fa", request_body = CodeRequest, security(("session" = [])),
    responses((status = 204, description = "Disattivata"),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`"),
              (status = 403, body = ErrorBody, description = "`auth.two_factor_mandatory`")))]
pub async fn disable(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(req): Json<CodeRequest>,
) -> Result<StatusCode, AppError> {
    if is_mandatory(&current).await? {
        return Err(AppError::TwoFactorMandatory);
    }
    if !check_code(&state, &current.tenant, current.id, &req.code).await? {
        return Err(AppError::InvalidCode);
    }
    db::table("account")
        .filter(col("id").eq(current.id))
        .update(values! {
            totp_secret_enc: None::<Vec<u8>>,
            totp_enabled_at: None::<laravel::time::Timestamp>,
            totp_last_step: None::<i64>,
        })
        .await?;
    db::table("recovery_code")
        .filter(col("account_id").eq(current.id))
        .delete()
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct VerifyRequest {
    /// Ricevuto dal login (risposta 202).
    pub challenge: String,
    /// Codice di 6 cifre dell'app, oppure un codice di recupero.
    pub code: String,
}

/// Secondo passaggio dell'accesso: con il codice giusto si apre la sessione.
#[utoipa::path(post, path = "/auth/2fa/verify", tag = "2fa", request_body = VerifyRequest,
    responses((status = 204, description = "Accesso riuscito, cookie di sessione impostato"),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`, `auth.token_invalid`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn verify(
    State(state): State<AppState>,
    tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    Json(req): Json<VerifyRequest>,
) -> Result<(CookieJar, StatusCode), AppError> {
    // SQL: token valido col suo account attivo, scadenza confrontata con l'ora del database
    let (token_id, account_id, email): (Uuid, Uuid, String) = crate::sql::query(
        "select t.id, t.account_id, lower(a.email) from auth_token t
         join account a on a.tenant_id = t.tenant_id and a.id = t.account_id
         where t.token_hash = $1 and t.purpose = 'login_2fa' and t.used_at is null and t.expires_at > now()
           and a.status = 'active'",
    )
    .bind(token_hash(&req.challenge)).optional()
    .await?
    .ok_or(AppError::TokenInvalid)?;
    let failures = db::table("login_attempt")
        .filter(col("email").eq(&email) & db::raw!("at > now() - interval '15 minutes'"))
        .count()
        .await?;
    if failures >= MAX_FAILURES {
        return Err(AppError::TooManyAttempts);
    }
    if !check_code(&state, &tenant, account_id, &req.code).await? {
        // il tentativo fallito resta anche se la risposta è un errore: fuori dalla richiesta
        crate::tenancy::run(tenant.id, async || {
            db::table("login_attempt")
                .insert(values! { email: &email })
                .await
        })
        .await?;
        return Err(AppError::InvalidCode);
    }
    // il token vale una volta sola: lo consuma chi lo segna per primo
    let used = db::table("auth_token")
        .filter(col("id").eq(token_id) & col("used_at").is_null())
        .update(values! { used_at: db::raw!("now()") })
        .await?;
    if used != 1 {
        return Err(AppError::TokenInvalid);
    }
    db::table("login_attempt")
        .filter(col("email").eq(&email))
        .delete()
        .await?;
    crate::auth::log_in(&auth, account_id).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}

/// Verifica fresca per le operazioni delicate (importare la configurazione): serve la verifica
/// in due passaggi attiva e un codice valido adesso, non basta la sessione.
pub async fn step_up(
    state: &AppState,
    current: &crate::auth::CurrentAccount,
    code: Option<&str>,
) -> Result<(), AppError> {
    if load(current.id).await?.totp_enabled_at.is_none() {
        return Err(AppError::TwoFactorSetupRequired);
    }
    let code = code.ok_or(AppError::InvalidCode)?;
    if check_code(state, &current.tenant, current.id, code).await? {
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
