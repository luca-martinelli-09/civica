//! Chi fa la richiesta: l'account della sessione dell'ente (`CurrentAccount`), con password, token
//! e apertura della sessione che usano gli handler dell'accesso (`http::handlers::sessions` e gli
//! altri). Gli handler sono in `src/http/handlers/`.

use argon2::PasswordVerifier as _;
use axum::http::request::Parts;
use rand::RngCore;
use rand::rngs::OsRng;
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
            let password_given = password;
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
                // un hash del vecchio gestionale si riconoscerebbe dal tempo
                check_dummy(password_given).await;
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
            check_dummy(password).await;
            Checked::Wrong
        }
    }
}

/// Un controllo vero contro un hash qualsiasi: stessi tempi di un account esistente.
async fn check_dummy(password: &str) {
    static DUMMY: tokio::sync::OnceCell<String> = tokio::sync::OnceCell::const_new();
    let dummy = DUMMY
        .get_or_init(async || {
            hash_password("password-che-non-esiste")
                .await
                .unwrap_or_default()
        })
        .await;
    let _ = laravel::hash::check(password, dummy).await;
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
}

impl CurrentAccount {
    /// Lavoro fuori dalla transazione della richiesta (resta anche se la richiesta fallisce),
    /// con l'account come autore.
    pub async fn detached<T, E: From<laravel::Error>>(
        &self,
        work: impl AsyncFnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        crate::tenancy::run_by(self.tenant.id, Some(self.id), None, work).await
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
        let path = parts.uri.path();
        let path = path.strip_prefix("/api").unwrap_or(path);
        if mcp.is_some_and(|call| !crate::actions::oauth::allows(&call.levels, &parts.method, path))
        {
            return Err(AppError::Forbidden("mcp.scope"));
        }
        // l'account: quello del token per un tool MCP, quello della sessione di Laravel altrimenti
        let account = match mcp {
            Some(call) => call.account_id,
            None => Auth::<crate::models::Account>::from_request_parts(parts, s)
                .await
                .map_err(|_| AppError::Unauthenticated)?
                .id()
                .await?
                .ok_or(AppError::Unauthenticated)?,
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
        crate::tenancy::act_as(id, None).await?;
        let current = Self {
            id,
            person_id,
            two_factor_setup_required: tenant.require_staff_2fa && has_roles && !two_factor_enabled,
            tenant,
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

/// Un tentativo alla volta per email e indirizzo, fino alla fine della richiesta: in parallelo
/// passerebbero tutti il controllo prima che il primo errore sia contato.
pub(crate) async fn one_login_at_a_time(email: &str) -> laravel::Result<()> {
    use crate::sql::Fetch as _;
    // SQL: lucchetto della transazione, che non è di nessuna tabella; senza attesa, o tante prove
    // insieme terrebbero occupate le connessioni di tutti
    let free: bool = crate::sql::query(
        "select pg_try_advisory_xact_lock(hashtextextended(
             'login|' || app_tenant()::text || '|' || $1 || '|' || coalesce(app_ip(), ''), 0))",
    )
    .bind(email)
    .scalar_one()
    .await?;
    if !free {
        return Err(AppError::TooManyAttempts.into());
    }
    Ok(())
}

/// Troppi accessi falliti con `email` (minuscola) dall'IP del client, o da tutti gli indirizzi.
pub(crate) async fn login_locked(email: &str) -> laravel::Result<bool> {
    // SQL: due conteggi in uno, l'IP del client è quello della transazione (`app_ip()`); un indirizzo
    // IPv6 vale per la sua rete /64, che è di un cliente solo
    let (from_ip, all) = crate::sql::query(
        "select count(*) filter (where ip is not distinct from app_ip()
                    or family(ip::inet) = 6 and family(app_ip()::inet) = 6
                       and network(set_masklen(ip::inet, 64)) = network(set_masklen(app_ip()::inet, 64))),
                count(*)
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

/// Quando è entrato chi ha la sessione (secondi).
const LOGGED_IN_AT: &str = "logged_in_at";
/// Quanto vale un accesso per le modifiche che darebbero un accesso nuovo.
const RECENT_LOGIN: i64 = 15 * 60;

/// Un accesso degli ultimi 15 minuti: lo chiede ciò che apre un altro modo di entrare (email di
/// accesso, passkey, verifica in due passaggi, chiavi dell'API), così una sessione rubata o lasciata
/// aperta non basta a tenersi l'account. Vale per chi entra con la password, una passkey, un link o
/// Google; mai per una chiave o un assistente.
pub struct RecentLogin;

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for RecentLogin {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, s: &S) -> Result<Self, Self::Rejection> {
        if crate::mcp::current().is_some() {
            return Err(AppError::LoginTooOld);
        }
        let session = laravel::session::Session::from_request_parts(parts, s)
            .await
            .map_err(|_| AppError::Unauthenticated)?;
        let since = laravel::now().timestamp().as_second() - RECENT_LOGIN;
        match session.get::<i64>(LOGGED_IN_AT) {
            Some(at) if at >= since => Ok(Self),
            _ => Err(AppError::LoginTooOld),
        }
    }
}

/// L'accesso di un account nella sessione di Laravel (cookie `sid`), con la riga di audit.
pub(crate) async fn log_in(
    auth: &Auth<crate::models::Account>,
    session: &laravel::session::Session,
    account_id: Uuid,
) -> Result<(), AppError> {
    let account = crate::models::Account::find_or_fail(account_id).await?;
    auth.login(&account).await?;
    session.put(LOGGED_IN_AT, laravel::now().timestamp().as_second());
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

/// Il cookie della sessione di un operatore della piattaforma (solo su `/api/platform`).
pub const OPERATOR_COOKIE: &str = "psid";

/// L'operatore della richiesta, dal cookie della console, con la verifica in due passaggi fatta:
/// una sessione che deve ancora attivarla o dare il codice riceve 403 `platform.two_factor_required`.
pub struct Operator {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    /// La sessione della richiesta, che il profilo non lascia chiudere da sé.
    pub session_id: Uuid,
    /// L'IP del client, per il registro delle azioni.
    pub ip: Option<String>,
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Operator {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        s: &S,
    ) -> Result<Self, Self::Rejection> {
        let session = OperatorSession::from_request_parts(parts, s).await?;
        if session.stage != "active" {
            return Err(AppError::PlatformTwoFactorRequired);
        }
        Ok(Self {
            id: session.operator_id,
            name: session.name,
            email: session.email,
            session_id: session.id,
            ip: client_of(parts).ip,
        })
    }
}

impl Operator {
    /// Come `RecentLogin`, per la console: un altro modo di entrare lo aggiunge solo chi è appena
    /// entrato.
    pub async fn require_recent_login(&self) -> Result<(), AppError> {
        let recent = db::table("platform.operator_session")
            .filter(
                col("id").eq(self.session_id)
                    & db::raw!("created_at > now() - make_interval(secs => {RECENT_LOGIN}::int)"),
            )
            .exists()
            .await?;
        if recent {
            Ok(())
        } else {
            Err(AppError::LoginTooOld)
        }
    }
}

/// IP e browser di chi fa la richiesta, per le sessioni della console e il registro.
pub struct Client {
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}

/// L'IP come lo legge Laravel (`tenancy::client_ip`, proxy fidati compresi) e il browser.
pub fn client_of(parts: &mut axum::http::request::Parts) -> Client {
    let empty = axum::http::Request::new(()).into_parts().0;
    let mut req =
        axum::http::Request::from_parts(std::mem::replace(parts, empty), axum::body::Body::empty());
    let ip = crate::tenancy::client_ip(&mut req).map(|ip| ip.to_string());
    *parts = req.into_parts().0;
    let user_agent = parts
        .headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.chars().take(300).collect());
    Client { ip, user_agent }
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Client {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        Ok(client_of(parts))
    }
}

/// La sessione della console in qualunque stadio (`setup`, `challenge`, `active`): solo per
/// `/platform/me` e per i passaggi della verifica.
pub struct OperatorSession {
    pub id: Uuid,
    pub operator_id: Uuid,
    pub name: String,
    pub email: String,
    pub stage: String,
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for OperatorSession {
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
        let row: Option<(Uuid, Uuid, String, String, String)> =
            db::table("platform.operator_session as s")
                .join(
                    "platform.operator as o",
                    col("o.id").eq(col("s.operator_id")),
                )
                .select(["s.id", "o.id", "o.name", "o.email", "s.stage"])
                .filter(
                    col("s.token_hash").eq(token_hash(&token))
                        & db::raw!("s.expires_at > now()")
                        & col("o.active").eq(true),
                )
                .first()
                .await?;
        let (id, operator_id, name, email, stage) = row.ok_or(AppError::Unauthenticated)?;
        Ok(Self {
            id,
            operator_id,
            name,
            email,
            stage,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_hash_di_prima_vale_e_va_rifatto() {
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
