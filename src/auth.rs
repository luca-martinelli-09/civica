//! Accesso per ente: login con email e password, sessioni server-side in cookie HttpOnly.

use std::sync::LazyLock;

use crate::State;
use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use axum::Json;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use rand::RngCore;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::AppState;
use crate::error::{AppError, ErrorBody};
use crate::tenancy::{Tenant, begin};

pub const SESSION_COOKIE: &str = "sid";
const SESSION_DAYS: i64 = 30;
/// Dopo `MAX_FAILURES` accessi falliti per la stessa email, stop per `LOCKOUT_MINUTES`.
const MAX_FAILURES: i64 = 5;
const LOCKOUT_MINUTES: i32 = 15;

pub fn hash_password(password: &str) -> String {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .expect("argon2 con parametri di default")
        .to_string()
}

pub(crate) fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|parsed| {
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    })
}

// Si verifica comunque una password quando l'account non esiste: i tempi di risposta non
// devono rivelare quali email sono registrate.
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| hash_password("password-che-non-esiste"));

pub(crate) fn new_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Nel database c'è solo l'hash del token: una copia del DB non permette di impersonare nessuno.
pub(crate) fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// Account autenticato nell'ente della richiesta.
#[derive(Clone, Debug)]
pub struct CurrentAccount {
    pub id: Uuid,
    pub person_id: Uuid,
    pub tenant: Tenant,
    /// Ha un ruolo, l'ente chiede la verifica in due passaggi e non l'ha ancora attivata.
    pub two_factor_setup_required: bool,
    /// Sessione aperta da un operatore della piattaforma per assistenza.
    pub operator_id: Option<Uuid>,
}

impl CurrentAccount {
    /// Transazione nell'ente dell'account, con l'account come autore delle scritture.
    pub async fn begin(&self, pool: &PgPool) -> Result<Transaction<'static, Postgres>, AppError> {
        crate::tenancy::begin_by(pool, self.tenant.id, Some(self.id), self.operator_id).await
    }
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for CurrentAccount {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, s: &S) -> Result<Self, Self::Rejection> {
        let crate::State(state) = crate::State::<AppState>::from_request_parts(parts, s).await?;
        let state = &state;
        let tenant = Tenant::from_request_parts(parts, state).await?;
        const COLUMNS: &str = "select a.id, a.person_id, a.totp_enabled_at is not null,
                    exists (select 1 from role_assignment ra where ra.account_id = a.id
                            and current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to))";
        // richiesta interna di un tool MCP: l'account del token, senza cookie
        let mcp = crate::mcp::current();
        if mcp.is_some_and(|call| !call.write && !parts.method.is_safe()) {
            return Err(AppError::Forbidden("mcp.write"));
        }
        let mut tx = begin(&state.pool, tenant.id).await?;
        let sql = match mcp {
            Some(_) => format!(
                "{COLUMNS}, null::uuid from account a where a.id = $1 and a.status = 'active'"
            ),
            None => format!(
                "{COLUMNS}, s.operator_id
                 from session s
                 join account a on a.tenant_id = s.tenant_id and a.id = s.account_id
                 where s.token_hash = $1 and s.expires_at > now() and a.status = 'active'"
            ),
        };
        let query = sqlx::query_as::<_, (Uuid, Uuid, bool, bool, Option<Uuid>)>(&sql);
        let row = match mcp {
            Some(call) => query.bind(call.account_id),
            None => {
                let jar = CookieJar::from_headers(&parts.headers);
                let token = jar.get(SESSION_COOKIE).ok_or(AppError::Unauthenticated)?;
                query.bind(token_hash(token.value()))
            }
        }
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;

        let (id, person_id, two_factor_enabled, has_roles, operator_id) =
            row.ok_or(AppError::Unauthenticated)?;
        crate::tenancy::act_as(id, operator_id).await?;
        let current = Self {
            id,
            person_id,
            // l'operatore entra come l'account, senza la sua verifica in due passaggi
            two_factor_setup_required: operator_id.is_none()
                && tenant.require_staff_2fa
                && has_roles
                && !two_factor_enabled,
            tenant,
            operator_id,
        };
        // Chi ha un ruolo senza la verifica in due passaggi può solo attivarla (o uscire).
        // Da Laravel il percorso ha il prefisso /api, dai tool MCP no.
        let path = parts.uri.path();
        let path = path.strip_prefix("/api").unwrap_or(path);
        let allowed = path == "/me" || path == "/auth/logout" || path.starts_with("/auth/2fa");
        if current.two_factor_setup_required && !allowed {
            return Err(AppError::TwoFactorSetupRequired);
        }
        Ok(current)
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// Accesso con email e password nell'ente del dominio; imposta il cookie di sessione.
#[utoipa::path(post, path = "/auth/login", tag = "auth", request_body = LoginRequest,
    responses((status = 204, description = "Accesso riuscito"),
              (status = 202, body = SecondStep, description = "Password giusta: serve il codice della verifica in due passaggi"),
              (status = 401, body = ErrorBody, description = "`auth.invalid_credentials`"),
              (status = 404, body = ErrorBody, description = "`tenant.not_found`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`: troppi accessi falliti con questa email, riprovare tra 15 minuti")))]
pub async fn login(
    State(state): State<AppState>,
    tenant: Tenant,
    jar: CookieJar,
    Json(req): Json<LoginRequest>,
) -> Result<LoginOutcome, AppError> {
    let email = req.email.trim().to_lowercase();
    let mut tx = begin(&state.pool, tenant.id).await?;
    let failures: i64 = sqlx::query_scalar(
        "select count(*) from login_attempt where email = $1 and at > now() - make_interval(mins => $2)",
    )
    .bind(&email)
    .bind(LOCKOUT_MINUTES)
    .fetch_one(&mut *tx)
    .await?;
    if failures >= MAX_FAILURES {
        return Err(AppError::TooManyAttempts);
    }

    let account: Option<(Uuid, Option<String>, String)> =
        sqlx::query_as("select id, password_hash, status from account where lower(email) = $1")
            .bind(&email)
            .fetch_optional(&mut *tx)
            .await?;

    let hash = account
        .as_ref()
        .and_then(|(_, hash, _)| hash.clone())
        .unwrap_or_else(|| DUMMY_HASH.clone());
    let password = req.password;
    let password_ok = tokio::task::spawn_blocking(move || verify_password(&password, &hash))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let account_id = match account {
        Some((id, Some(_), status)) if password_ok && status == "active" => id,
        _ => {
            // il tentativo fallito resta anche se la risposta è un errore
            sqlx::query("insert into login_attempt (email) values ($1)")
                .bind(&email)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Err(AppError::InvalidCredentials);
        }
    };
    let two_factor: bool =
        sqlx::query_scalar("select totp_enabled_at is not null from account where id = $1")
            .bind(account_id)
            .fetch_one(&mut *tx)
            .await?;
    if two_factor {
        // password giusta: i tentativi falliti restano finché non arriva anche il codice
        let challenge = crate::twofa::start_challenge(&mut tx, account_id).await?;
        tx.commit().await?;
        return Ok(LoginOutcome::SecondStep(Json(SecondStep { challenge })));
    }
    sqlx::query("delete from login_attempt where email = $1")
        .bind(&email)
        .execute(&mut *tx)
        .await?;
    let token = start_session(&mut tx, account_id).await?;
    tx.commit().await?;
    Ok(LoginOutcome::Session(
        jar.add(session_cookie(&state, token)),
    ))
}

/// Dopo la password serve il codice della verifica in due passaggi (`/auth/2fa/verify`).
#[derive(Serialize, utoipa::ToSchema)]
pub struct SecondStep {
    /// Valido 5 minuti, da mandare con il codice.
    pub challenge: String,
}

pub enum LoginOutcome {
    Session(CookieJar),
    SecondStep(Json<SecondStep>),
}

impl IntoResponse for LoginOutcome {
    fn into_response(self) -> Response {
        match self {
            Self::Session(jar) => (jar, StatusCode::NO_CONTENT).into_response(),
            Self::SecondStep(body) => (StatusCode::ACCEPTED, body).into_response(),
        }
    }
}

/// Nuova sessione per l'account, con la riga di audit dell'accesso. Restituisce il token in chiaro.
pub(crate) async fn start_session(
    conn: &mut PgConnection,
    account_id: Uuid,
) -> Result<String, AppError> {
    let token = new_token();
    sqlx::query(
        "insert into session (account_id, token_hash, expires_at)
         values ($1, $2, now() + make_interval(days => $3))",
    )
    .bind(account_id)
    .bind(token_hash(&token))
    .bind(SESSION_DAYS as i32)
    .execute(&mut *conn)
    .await?;
    sqlx::query("update account set last_login_at = now() where id = $1")
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("insert into audit_log (account_id, action, entity, entity_id) values ($1, 'login', 'account', $1)")
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    Ok(token)
}

/// Nessun attributo Domain: il cookie vale solo sul dominio di questo ente.
pub(crate) fn session_cookie(state: &AppState, token: String) -> Cookie<'static> {
    Cookie::build((SESSION_COOKIE, token))
        .http_only(true)
        .secure(state.secure_cookies)
        .same_site(SameSite::Lax)
        .path("/")
        .max_age(time::Duration::days(SESSION_DAYS))
        .build()
}

/// Chiude la sessione corrente.
#[utoipa::path(post, path = "/auth/logout", tag = "auth", security(("session" = [])),
    responses((status = 204, description = "Sessione chiusa"),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn logout(
    State(state): State<AppState>,
    account: CurrentAccount,
    jar: CookieJar,
) -> Result<(CookieJar, StatusCode), AppError> {
    if let Some(cookie) = jar.get(SESSION_COOKIE) {
        let mut tx = account.begin(&state.pool).await?;
        sqlx::query("delete from session where token_hash = $1")
            .bind(token_hash(cookie.value()))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok((
        jar.remove(Cookie::build(SESSION_COOKIE).path("/")),
        StatusCode::NO_CONTENT,
    ))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Me {
    pub account_id: Uuid,
    pub email: String,
    pub locale: Option<String>,
    /// Lingua predefinita dell'ente, per chi non ne ha scelta una.
    pub tenant_locale: String,
    pub first_name: String,
    pub last_name: String,
    pub tenant_slug: String,
    pub two_factor_enabled: bool,
    /// Finché è vero, l'API risponde solo a `/me`, `/auth/logout` e `/auth/2fa/*`.
    pub two_factor_setup_required: bool,
    /// Ruoli validi oggi (per esempio per scrivere una nota visibile a uno di essi).
    #[sqlx(json)]
    pub roles: Vec<MyRole>,
    /// L'operatore della piattaforma che sta usando questa sessione per assistenza.
    pub support_operator: Option<String>,
    /// L'ente è in sola lettura per un abbonamento non pagato.
    pub read_only: bool,
    /// Moduli che l'ente ha tolto dal menu.
    pub hidden_modules: Vec<String>,
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct MyRole {
    pub id: Uuid,
    pub name: String,
}

/// Account e persona collegati alla sessione.
#[utoipa::path(get, path = "/me", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Me),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn me(
    State(state): State<AppState>,
    account: CurrentAccount,
) -> Result<Json<Me>, AppError> {
    let mut tx = account.begin(&state.pool).await?;
    let me = sqlx::query_as::<_, Me>(
        "select a.id as account_id, a.email, a.locale, p.first_name, p.last_name, $2 as tenant_slug,
                (select o.name from platform.operator o where o.id = $4) as support_operator,
                $5 as read_only, $6 as tenant_locale,
                (select t.hidden_modules from platform.tenant t where t.id = a.tenant_id) as hidden_modules,
                a.totp_enabled_at is not null as two_factor_enabled, $3 as two_factor_setup_required,
                coalesce((select jsonb_agg(distinct jsonb_build_object('id', r.id, 'name',
                                  coalesce(r.name_i18n ->> t.default_locale, r.name_i18n ->> 'it')))
                          from role_assignment ra
                          join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
                          join platform.tenant t on t.id = ra.tenant_id
                          where ra.account_id = a.id and current_date >= ra.valid_from
                            and (ra.valid_to is null or current_date <= ra.valid_to)), '[]') as roles
         from account a join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
         where a.id = $1",
    )
    .bind(account.id)
    .bind(&account.tenant.slug)
    .bind(account.two_factor_setup_required)
    .bind(account.operator_id)
    .bind(account.tenant.read_only)
    .bind(&account.tenant.default_locale)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(me))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_verificata_solo_se_corretta() {
        let hash = hash_password("corretta");
        assert!(verify_password("corretta", &hash));
        assert!(!verify_password("sbagliata", &hash));
        assert!(!verify_password("corretta", "non-un-hash"));
    }

    #[test]
    fn token_unici_e_hash_stabili() {
        let (a, b) = (new_token(), new_token());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert_eq!(token_hash(&a), token_hash(&a));
        assert_ne!(token_hash(&a), token_hash(&b));
    }
}
