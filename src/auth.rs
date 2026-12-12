//! Chi fa la richiesta: l'account della sessione dell'ente (`CurrentAccount`), con password, token
//! e apertura della sessione che usano gli handler dell'accesso (`http::handlers::sessions` e gli
//! altri). Gli handler sono in `src/http/handlers/`.

use argon2::PasswordVerifier as _;
use axum::http::request::Parts;
use rand::RngCore;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::sql::Fetch as _;
use crate::tenancy::Tenant;
use laravel::auth::Auth;
use laravel::db::{self, col, values};

pub const SESSION_COOKIE: &str = "sid";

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
                             and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to))"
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

/// Accessi falliti in 15 minuti oltre cui l'accesso si ferma: per email e IP, così chi sbaglia da
/// un indirizzo non blocca il titolare dagli altri; per la sola email un tetto più alto, che tiene
/// basso anche un attacco distribuito su molti indirizzi.
const MAX_FAILURES_PER_IP: i64 = 5;
const MAX_FAILURES_PER_EMAIL: i64 = 50;

/// Troppi accessi falliti con `email` (minuscola) dall'IP del client, o da tutti gli indirizzi.
pub(crate) async fn login_locked(email: &str) -> laravel::Result<bool> {
    // SQL: due conteggi in uno, l'IP del client è quello della transazione (`app_ip()`)
    let (from_ip, all) = crate::sql::query(
        "select count(*) filter (where ip is not distinct from app_ip()), count(*)
         from login_attempt where email = $1 and at > now() - interval '15 minutes'",
    )
    .bind(email)
    .one::<(i64, i64)>()
    .await?;
    Ok(from_ip >= MAX_FAILURES_PER_IP || all >= MAX_FAILURES_PER_EMAIL)
}

/// Dopo un accesso riuscito si azzerano i tentativi falliti di quell'IP; quelli degli altri
/// indirizzi restano nel tetto per email.
pub(crate) async fn clear_login_failures(email: &str) -> laravel::Result<()> {
    db::table("login_attempt")
        .filter(col("email").eq(email) & db::raw!("ip is not distinct from app_ip()"))
        .delete()
        .await?;
    Ok(())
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
            ip: db::raw!("nullif(current_setting('app.ip', true), '')"),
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

/// Il cookie della sessione di un operatore della piattaforma (solo su `/api/platform`).
pub const OPERATOR_COOKIE: &str = "psid";

/// L'operatore della richiesta, dal cookie della console.
pub struct Operator {
    pub id: Uuid,
    pub name: String,
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Operator {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        s: &S,
    ) -> Result<Self, Self::Rejection> {
        let crate::State(_state) = crate::State::<AppState>::from_request_parts(parts, s).await?;
        let jar = axum_extra::extract::CookieJar::from_headers(&parts.headers);
        let token = jar
            .get(OPERATOR_COOKIE)
            .ok_or(AppError::Unauthenticated)?
            .value()
            .to_owned();
        let row: Option<(Uuid, String)> = db::table("platform.operator_session as s")
            .join(
                "platform.operator as o",
                col("o.id").eq(col("s.operator_id")),
            )
            .select(["o.id", "o.name"])
            .filter(
                col("s.token_hash").eq(token_hash(&token))
                    & db::raw!("s.expires_at > now()")
                    & col("o.active").eq(true),
            )
            .first()
            .await?;
        let (id, name) = row.ok_or(AppError::Unauthenticated)?;
        Ok(Self { id, name })
    }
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
