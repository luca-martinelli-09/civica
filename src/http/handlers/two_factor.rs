//! La verifica in due passaggi dell'account: stato, preparazione, attivazione, disattivazione e
//! secondo passaggio dell'accesso. Le regole dei codici sono in `actions::two_factor`.

use crate::http::Valid;
use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::Inject;
use serde::Serialize;
use totp_rs::Secret;
use uuid::Uuid;

use crate::AppState;
use crate::actions::two_factor::{
    CONTEXT, MAX_FAILURES, check_code, is_mandatory, load, replace_recovery_codes, totp,
};
use crate::auth::{CurrentAccount, token_hash};
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::sql::Fetch as _;
use crate::tenancy::Tenant;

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
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<TwoFactorStatus>> {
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
    state: Inject<AppState>,
    current: CurrentAccount,
) -> laravel::Result<Json<TwoFactorSetup>> {
    let account = load(current.id).await?;
    if account.totp_enabled_at.is_some() {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<Json<RecoveryCodes>> {
    if load(current.id).await?.totp_enabled_at.is_some() {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
    }
    // solo un codice dell'app: i codici di recupero non esistono ancora
    if req.code.trim().len() != 6
        || !check_code(&state, &current.tenant, current.id, &req.code).await?
    {
        return Err(AppError::InvalidCode.into());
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

/// Disattiva la verifica (non per chi ha un ruolo, se l'ente la chiede); serve un codice valido.
#[utoipa::path(post, path = "/auth/2fa/disable", tag = "2fa", request_body = CodeRequest, security(("session" = [])),
    responses((status = 204, description = "Disattivata"),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`"),
              (status = 403, body = ErrorBody, description = "`auth.two_factor_mandatory`")))]
pub async fn disable(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<NoContent> {
    if is_mandatory(&current).await? {
        return Err(AppError::TwoFactorMandatory.into());
    }
    if !check_code(&state, &current.tenant, current.id, &req.code).await? {
        return Err(AppError::InvalidCode.into());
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
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
    state: Inject<AppState>,
    tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Json(req): Json<VerifyRequest>,
) -> laravel::Result<(CookieJar, StatusCode)> {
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
        return Err(AppError::TooManyAttempts.into());
    }
    if !check_code(&state, &tenant, account_id, &req.code).await? {
        // il tentativo fallito resta anche se la risposta è un errore: fuori dalla richiesta
        crate::tenancy::run(tenant.id, async || {
            db::table("login_attempt")
                .insert(values! { email: &email })
                .await
        })
        .await?;
        return Err(AppError::InvalidCode.into());
    }
    // il token vale una volta sola: lo consuma chi lo segna per primo
    let used = db::table("auth_token")
        .filter(col("id").eq(token_id) & col("used_at").is_null())
        .update(values! { used_at: db::raw!("now()") })
        .await?;
    if used != 1 {
        return Err(AppError::TokenInvalid.into());
    }
    db::table("login_attempt")
        .filter(col("email").eq(&email))
        .delete()
        .await?;
    crate::auth::log_in(&auth, account_id).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}
