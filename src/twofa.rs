//! Verifica in due passaggi con TOTP (app di autenticazione, RFC 6238) e codici di recupero.
//! Il segreto si salva cifrato con la chiave dell'ente; i codici di recupero solo come hash.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::State;
use axum::Json;
use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use totp_rs::{Algorithm, Secret, TOTP};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token, session_cookie, start_session, token_hash};
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::tenancy::{Tenant, begin};

const CONTEXT: &str = "account.totp";
const STEP_SECONDS: u64 = 30;
const RECOVERY_CODES: usize = 10;
const CHALLENGE_MINUTES: i32 = 5;
const MAX_FAILURES: i64 = 5;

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

struct AccountTotp {
    email: String,
    secret_enc: Option<Vec<u8>>,
    enabled: bool,
}

async fn load(conn: &mut PgConnection, account_id: Uuid) -> Result<AccountTotp, AppError> {
    let (email, secret_enc, enabled): (String, Option<Vec<u8>>, bool) = sqlx::query_as(
        "select email, totp_secret_enc, totp_enabled_at is not null from account where id = $1",
    )
    .bind(account_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(AccountTotp {
        email,
        secret_enc,
        enabled,
    })
}

/// Controlla un codice dell'app (6 cifre) o un codice di recupero, che poi non vale più.
async fn check_code(
    conn: &mut PgConnection,
    state: &AppState,
    tenant: &Tenant,
    account_id: Uuid,
    code: &str,
) -> Result<bool, AppError> {
    let code = code.trim();
    let account = load(conn, account_id).await?;
    if code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()) {
        let Some(secret_enc) = account.secret_enc else {
            return Ok(false);
        };
        let secret =
            crypto::decrypt(conn, &state.master_key, tenant.id, CONTEXT, &secret_enc).await?;
        let Some(step) = matching_step(
            &totp(secret, &tenant.slug, &account.email)?,
            code,
            now_step(),
        ) else {
            return Ok(false);
        };
        // lo stesso codice (o uno più vecchio) non vale una seconda volta
        let used = sqlx::query(
            "update account set totp_last_step = $2 where id = $1 and (totp_last_step is null or totp_last_step < $2)",
        )
        .bind(account_id)
        .bind(step as i64)
        .execute(&mut *conn)
        .await?;
        return Ok(used.rows_affected() == 1);
    }
    let used = sqlx::query(
        "update recovery_code set used_at = now()
         where id = (select id from recovery_code where account_id = $1 and code_hash = $2 and used_at is null limit 1)",
    )
    .bind(account_id)
    .bind(Sha256::digest(normalize_recovery(code).as_bytes()).to_vec())
    .execute(&mut *conn)
    .await?;
    Ok(used.rows_affected() == 1)
}

/// Dopo la password giusta: token di 5 minuti per il secondo passaggio.
pub(crate) async fn start_challenge(
    conn: &mut PgConnection,
    account_id: Uuid,
) -> Result<String, AppError> {
    let token = new_token();
    sqlx::query(
        "insert into auth_token (account_id, purpose, token_hash, expires_at)
         values ($1, 'login_2fa', $2, now() + make_interval(mins => $3))",
    )
    .bind(account_id)
    .bind(token_hash(&token))
    .bind(CHALLENGE_MINUTES)
    .execute(conn)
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
pub async fn status(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<TwoFactorStatus>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let account = load(&mut tx, current.id).await?;
    let left: i64 = sqlx::query_scalar(
        "select count(*) from recovery_code where account_id = $1 and used_at is null",
    )
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    let mandatory = is_mandatory(&mut tx, &current).await?;
    tx.commit().await?;
    Ok(Json(TwoFactorStatus {
        enabled: account.enabled,
        mandatory,
        recovery_codes_left: left,
    }))
}

async fn is_mandatory(conn: &mut PgConnection, current: &CurrentAccount) -> Result<bool, AppError> {
    if !current.tenant.require_staff_2fa {
        return Ok(false);
    }
    Ok(sqlx::query_scalar(
        "select exists (select 1 from role_assignment where account_id = $1
                        and current_date >= valid_from and (valid_to is null or current_date <= valid_to))",
    )
    .bind(current.id)
    .fetch_one(conn)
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
    let mut tx = current.begin(&state.pool).await?;
    let account = load(&mut tx, current.id).await?;
    if account.enabled {
        return Err(AppError::TwoFactorAlreadyEnabled);
    }
    let secret = Secret::generate_secret()
        .to_bytes()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let encrypted = crypto::encrypt(
        &mut tx,
        &state.master_key,
        current.tenant.id,
        CONTEXT,
        &secret,
    )
    .await?;
    sqlx::query("update account set totp_secret_enc = $2, totp_last_step = null where id = $1")
        .bind(current.id)
        .bind(encrypted)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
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
    let mut tx = current.begin(&state.pool).await?;
    if load(&mut tx, current.id).await?.enabled {
        return Err(AppError::TwoFactorAlreadyEnabled);
    }
    // solo un codice dell'app: i codici di recupero non esistono ancora
    if req.code.trim().len() != 6
        || !check_code(&mut tx, &state, &current.tenant, current.id, &req.code).await?
    {
        return Err(AppError::InvalidCode);
    }
    sqlx::query("update account set totp_enabled_at = now() where id = $1")
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    let codes = replace_recovery_codes(&mut tx, current.id).await?;
    tx.commit().await?;
    Ok(Json(RecoveryCodes {
        recovery_codes: codes,
    }))
}

async fn replace_recovery_codes(
    conn: &mut PgConnection,
    account_id: Uuid,
) -> Result<Vec<String>, AppError> {
    sqlx::query("delete from recovery_code where account_id = $1")
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    let codes: Vec<String> = (0..RECOVERY_CODES).map(|_| new_recovery_code()).collect();
    for code in &codes {
        sqlx::query("insert into recovery_code (account_id, code_hash) values ($1, $2)")
            .bind(account_id)
            .bind(Sha256::digest(normalize_recovery(code).as_bytes()).to_vec())
            .execute(&mut *conn)
            .await?;
    }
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
    let mut tx = current.begin(&state.pool).await?;
    if !load(&mut tx, current.id).await?.enabled
        || !check_code(&mut tx, &state, &current.tenant, current.id, &req.code).await?
    {
        return Err(AppError::InvalidCode);
    }
    let codes = replace_recovery_codes(&mut tx, current.id).await?;
    tx.commit().await?;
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
    let mut tx = current.begin(&state.pool).await?;
    if is_mandatory(&mut tx, &current).await? {
        return Err(AppError::TwoFactorMandatory);
    }
    if !check_code(&mut tx, &state, &current.tenant, current.id, &req.code).await? {
        return Err(AppError::InvalidCode);
    }
    sqlx::query("update account set totp_secret_enc = null, totp_enabled_at = null, totp_last_step = null where id = $1")
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("delete from recovery_code where account_id = $1")
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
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
    jar: CookieJar,
    Json(req): Json<VerifyRequest>,
) -> Result<(CookieJar, StatusCode), AppError> {
    let mut tx = begin(&state.pool, tenant.id).await?;
    let (token_id, account_id, email): (Uuid, Uuid, String) = sqlx::query_as(
        "select t.id, t.account_id, lower(a.email) from auth_token t
         join account a on a.tenant_id = t.tenant_id and a.id = t.account_id
         where t.token_hash = $1 and t.purpose = 'login_2fa' and t.used_at is null and t.expires_at > now()
           and a.status = 'active'",
    )
    .bind(token_hash(&req.challenge))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::TokenInvalid)?;
    let failures: i64 = sqlx::query_scalar(
        "select count(*) from login_attempt where email = $1 and at > now() - interval '15 minutes'",
    )
    .bind(&email)
    .fetch_one(&mut *tx)
    .await?;
    if failures >= MAX_FAILURES {
        return Err(AppError::TooManyAttempts);
    }
    if !check_code(&mut tx, &state, &tenant, account_id, &req.code).await? {
        sqlx::query("insert into login_attempt (email) values ($1)")
            .bind(&email)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(AppError::InvalidCode);
    }
    sqlx::query("update auth_token set used_at = now() where id = $1")
        .bind(token_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("delete from login_attempt where email = $1")
        .bind(&email)
        .execute(&mut *tx)
        .await?;
    let session = start_session(&mut tx, account_id).await?;
    tx.commit().await?;
    Ok((
        jar.add(session_cookie(&state, session)),
        StatusCode::NO_CONTENT,
    ))
}

/// Verifica fresca per le operazioni delicate (importare la configurazione): serve la verifica
/// in due passaggi attiva e un codice valido adesso, non basta la sessione.
pub async fn step_up(
    conn: &mut PgConnection,
    state: &AppState,
    current: &crate::auth::CurrentAccount,
    code: Option<&str>,
) -> Result<(), AppError> {
    if !load(conn, current.id).await?.enabled {
        return Err(AppError::TwoFactorSetupRequired);
    }
    let code = code.ok_or(AppError::InvalidCode)?;
    if check_code(conn, state, &current.tenant, current.id, code).await? {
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
