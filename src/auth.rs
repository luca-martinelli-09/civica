//! Accesso per ente: login con email e password, sessioni server-side in cookie HttpOnly.

use crate::sql::Fetch as _;

use argon2::PasswordVerifier as _;
use axum::Json;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use axum_extra::extract::CookieJar;
use rand::RngCore;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::error::{AppError, ErrorBody};
use crate::tenancy::Tenant;
use laravel::auth::Auth;
use laravel::db::{self, col, values};

pub const SESSION_COOKIE: &str = "sid";
/// Dopo `MAX_FAILURES` accessi falliti per la stessa email, stop per `LOCKOUT_MINUTES`.
const MAX_FAILURES: u64 = 5;
const LOCKOUT_MINUTES: i32 = 15;

/// L'hash di una password nuova: bcrypt, con l'hashing di Laravel (`BCRYPT_ROUNDS`).
pub async fn hash_password(password: &str) -> laravel::Result<String> {
    Ok(laravel::hash::make(password).await?.into_string())
}

/// L'esito del controllo di una password.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Checked {
    Wrong,
    Right,
    /// Giusta, con un hash da rifare: argon2 di prima di Laravel, o bcrypt con meno giri.
    Rehash,
}

/// Controlla una password contro l'hash salvato. Senza hash (o account) ci mette lo stesso tempo:
/// i tempi di risposta non rivelano quali email sono registrate. Gli hash argon2 di prima del
/// passaggio a Laravel valgono ancora, e si rifanno in bcrypt al primo accesso riuscito.
pub(crate) async fn check_password(password: &str, hash: Option<&str>) -> Checked {
    match hash {
        Some(hash) if hash.starts_with("$argon2") => {
            let (password, hash) = (password.to_owned(), hash.to_owned());
            let right = tokio::task::spawn_blocking(move || {
                argon2::PasswordHash::new(&hash).is_ok_and(|parsed| {
                    argon2::Argon2::default()
                        .verify_password(password.as_bytes(), &parsed)
                        .is_ok()
                })
            })
            .await
            .unwrap_or(false);
            if right {
                Checked::Rehash
            } else {
                Checked::Wrong
            }
        }
        Some(hash) => {
            if !laravel::hash::check(password, hash).await {
                Checked::Wrong
            } else if laravel::hash::needs_rehash(hash) {
                Checked::Rehash
            } else {
                Checked::Right
            }
        }
        None => {
            // un controllo vero contro un hash qualsiasi: stessi tempi di un account esistente
            static DUMMY: tokio::sync::OnceCell<String> = tokio::sync::OnceCell::const_new();
            let dummy = DUMMY
                .get_or_init(async || {
                    hash_password("password-che-non-esiste")
                        .await
                        .unwrap_or_default()
                })
                .await;
            let _ = laravel::hash::check(password, dummy).await;
            Checked::Wrong
        }
    }
}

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
    /// Lavoro fuori dalla transazione della richiesta (resta anche se la richiesta fallisce),
    /// con l'account come autore.
    pub async fn detached<T, E: From<laravel::Error>>(
        &self,
        work: impl AsyncFnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        crate::tenancy::run_by(self.tenant.id, Some(self.id), self.operator_id, work).await
    }
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for CurrentAccount {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, s: &S) -> Result<Self, Self::Rejection> {
        let crate::State(state) = crate::State::<AppState>::from_request_parts(parts, s).await?;
        let state = &state;
        let tenant = Tenant::from_request_parts(parts, state).await?;
        // richiesta interna di un tool MCP: l'account del token, senza cookie
        let mcp = crate::mcp::current();
        if mcp.is_some_and(|call| !call.write && !parts.method.is_safe()) {
            return Err(AppError::Forbidden("mcp.write"));
        }
        // l'account: quello del token per un tool MCP, quello della sessione di Laravel altrimenti
        let (account, operator_id) = match mcp {
            Some(call) => (call.account_id, None),
            None => {
                let auth = Auth::<crate::models::Account>::from_request_parts(parts, s)
                    .await
                    .map_err(|_| AppError::Unauthenticated)?;
                let account = auth.id().await?.ok_or(AppError::Unauthenticated)?;
                let session = laravel::session::Session::from_request_parts(parts, s)
                    .await
                    .map_err(|_| AppError::Unauthenticated)?;
                // l'accesso di supporto di un operatore vale fino alla fine dell'accesso
                let support: Option<Support> = session.get(SUPPORT);
                if support
                    .as_ref()
                    .is_some_and(|s| s.until <= chrono::Utc::now())
                {
                    auth.logout().await?;
                    return Err(AppError::Unauthenticated);
                }
                (account, support.map(|s| s.operator))
            }
        };
        let row = db::table("account as a")
            .select((
                "a.id",
                "a.person_id",
                db::raw!("a.totp_enabled_at is not null").alias("two_factor_enabled"),
                db::raw!(
                    "exists (select 1 from role_assignment ra where ra.account_id = a.id
                             and current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to))"
                )
                .alias("has_roles"),
            ))
            .filter(col("a.id").eq(account) & col("a.status").eq("active"))
            .first::<(Uuid, Uuid, bool, bool)>()
            .await?;
        let (id, person_id, two_factor_enabled, has_roles) =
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
    tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    Json(req): Json<LoginRequest>,
) -> Result<LoginOutcome, AppError> {
    let email = req.email.trim().to_lowercase();
    let minutes = LOCKOUT_MINUTES;
    let failures = db::table("login_attempt")
        .filter(
            col("email").eq(&email)
                & db::raw!("at > now() - make_interval(mins => {minutes}::int)"),
        )
        .count()
        .await?;
    if failures >= MAX_FAILURES {
        return Err(AppError::TooManyAttempts);
    }

    let account: Option<(Uuid, Option<String>, String)> = db::table("account")
        .select(["id", "password_hash", "status"])
        .filter(db::raw!("lower(email) = {email}"))
        .first()
        .await?;

    let hash = account.as_ref().and_then(|(_, hash, _)| hash.as_deref());
    let checked = check_password(&req.password, hash).await;

    let account_id = match account {
        Some((id, Some(_), status)) if checked != Checked::Wrong && status == "active" => id,
        _ => {
            // il tentativo fallito resta anche se la risposta è un errore: fuori dalla richiesta
            crate::tenancy::run(tenant.id, async || {
                db::table("login_attempt")
                    .insert(values! { email: &email })
                    .await
            })
            .await?;
            return Err(AppError::InvalidCredentials);
        }
    };
    if checked == Checked::Rehash {
        db::table("account")
            .filter(col("id").eq(account_id))
            .update(values! { password_hash: hash_password(&req.password).await? })
            .await?;
    }
    let two_factor = crate::models::Account::find_or_fail(account_id)
        .await?
        .totp_enabled_at
        .is_some();
    if two_factor {
        // password giusta: i tentativi falliti restano finché non arriva anche il codice
        let challenge = crate::twofa::start_challenge(account_id).await?;
        return Ok(LoginOutcome::SecondStep(Json(SecondStep { challenge })));
    }
    db::table("login_attempt")
        .filter(col("email").eq(&email))
        .delete()
        .await?;
    crate::auth::log_in(&auth, account_id).await?;
    Ok(LoginOutcome::Session(jar))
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

impl laravel::http::IntoResponse for LoginOutcome {
    fn into_response(self) -> laravel::http::Response {
        laravel::http::Response::new(axum::response::IntoResponse::into_response(self))
    }
}

impl IntoResponse for LoginOutcome {
    fn into_response(self) -> Response {
        match self {
            Self::Session(jar) => (jar, StatusCode::NO_CONTENT).into_response(),
            Self::SecondStep(body) => (StatusCode::ACCEPTED, body).into_response(),
        }
    }
}

/// L'accesso di un account nella sessione di Laravel (cookie `sid`), con la riga di audit.
pub(crate) async fn log_in(
    auth: &Auth<crate::models::Account>,
    account_id: Uuid,
) -> Result<(), AppError> {
    let account = crate::models::Account::find_or_fail(account_id).await?;
    auth.login(&account).await?;
    db::table("account")
        .filter(col("id").eq(account_id))
        .update(values! { last_login_at: db::raw!("now()") })
        .await?;
    // con l'IP del client (dietro un proxy fidato, quello di `X-Forwarded-For`)
    db::table("audit_log")
        .insert(values! {
            account_id: account_id,
            ip: db::raw!("nullif(current_setting('app.ip', true), '')::inet"),
            action: "login",
            entity: "account",
            entity_id: account_id,
        })
        .await?;
    Ok(())
}

/// Nella sessione: l'accesso è di un operatore della piattaforma, per assistenza, fino a `until`.
pub(crate) const SUPPORT: &str = "support";

#[derive(Serialize, Deserialize)]
pub(crate) struct Support {
    pub operator: Uuid,
    pub until: chrono::DateTime<chrono::Utc>,
}

/// Chiude la sessione corrente.
#[utoipa::path(post, path = "/auth/logout", tag = "auth", security(("session" = [])),
    responses((status = 204, description = "Sessione chiusa"),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn logout(
    _account: CurrentAccount,
    auth: Auth<crate::models::Account>,
) -> Result<StatusCode, AppError> {
    auth.logout().await?;
    Ok(StatusCode::NO_CONTENT)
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
pub async fn me(account: CurrentAccount) -> Result<Json<Me>, AppError> {
    // SQL: ruoli di oggi in un `jsonb_agg` e campi da tabelle della piattaforma
    let me = crate::sql::query(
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
    .bind(&account.tenant.default_locale).one::<Me>()
    .await?;
    Ok(Json(me))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_verificata_solo_se_corretta() {
        // gli hash argon2 di prima di Laravel valgono ancora (e vanno rifatti)
        let salt = argon2::password_hash::SaltString::from_b64("c2FsZS1kaS1wcm92YQ").unwrap();
        let old =
            argon2::PasswordHasher::hash_password(&argon2::Argon2::default(), b"corretta", &salt)
                .unwrap()
                .to_string();
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        assert!(rt.block_on(check_password("corretta", Some(&old))) == Checked::Rehash);
        assert!(rt.block_on(check_password("sbagliata", Some(&old))) == Checked::Wrong);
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
