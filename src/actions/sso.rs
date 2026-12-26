//! Accesso con Google e Microsoft (OpenID Connect, codice con PKCE). Il fornitore richiama un solo
//! indirizzo della piattaforma (`SSO_CALLBACK_BASE`), che riconosce l'ente dallo stato salvato e
//! passa al dominio di partenza con il token di passaggio (decisione D1). Un'identità esterna
//! vale solo nell'ente in cui è collegata; la prima volta si collega all'account attivo con la
//! stessa email, se il fornitore la dichiara verificata.

//!
//! Qui fornitori, scambio del codice e controllo delle affermazioni; gli handler sono in
//! `sso_providers`, `sso_logins` e `sso_dev`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::db::{self, col, values};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::actions::domains::{HANDOFF_SECONDS, handoff_url};
use crate::auth::{new_token, token_hash};
use crate::error::AppError;

pub struct Provider {
    pub id: &'static str,
    pub label: &'static str,
    pub authorize_url: String,
    token_url: String,
    /// L'emittente del token deve cominciare così (Microsoft ne ha uno per ogni organizzazione).
    issuer_prefix: String,
    pub client_id: String,
    client_secret: String,
}

/// Dati dell'utente letti dal token del fornitore, già controllati.
#[derive(Debug)]
pub struct Identity {
    pub subject: String,
    pub email: Option<String>,
    pub email_verified: bool,
}

pub type ExchangeFuture = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;

/// Scambio del codice con il token del fornitore: restituisce le affermazioni dell'`id_token`.
/// Nei test e in sviluppo il fornitore `dev` non va in rete.
pub trait CodeExchange: Send + Sync {
    fn exchange(&self, token_url: String, form: Vec<(&'static str, String)>) -> ExchangeFuture;
}

/// Il client HTTP di Laravel: pool condiviso e tempi massimi predefiniti (30 s, 10 per collegarsi).
#[derive(Default)]
pub struct HttpExchange;

impl CodeExchange for HttpExchange {
    fn exchange(&self, token_url: String, form: Vec<(&'static str, String)>) -> ExchangeFuture {
        Box::pin(async move {
            let res: Value = laravel::http::client::post(token_url)
                .form(form)
                .await
                .and_then(|r| r.json())
                .map_err(|e| e.to_string())?;
            let token = res["id_token"].as_str().ok_or("risposta senza id_token")?;
            // Token ricevuto direttamente dal fornitore in TLS: per OIDC Core §3.1.3.7 basta
            // il canale a garantirne l'origine, senza verificare la firma.
            let payload = token.split('.').nth(1).ok_or("id_token malformato")?;
            let bytes = URL_SAFE_NO_PAD.decode(payload).map_err(|e| e.to_string())?;
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())
        })
    }
}

pub struct Sso {
    pub providers: Vec<Provider>,
    /// Origine a cui i fornitori rimandano (`https://accesso.piattaforma.it`).
    pub callback_base: Option<String>,
    pub exchange: Arc<dyn CodeExchange>,
}

impl Sso {
    /// Dalle variabili d'ambiente: un fornitore è attivo solo se ha le sue credenziali.
    /// `SSO_DEV=true` aggiunge il fornitore finto di sviluppo.
    pub fn from_env() -> Self {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let mut providers = vec![];
        if let (Some(id), Some(secret)) =
            (env("SSO_GOOGLE_CLIENT_ID"), env("SSO_GOOGLE_CLIENT_SECRET"))
        {
            providers.push(Provider {
                id: "google",
                label: "Google",
                authorize_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
                token_url: "https://oauth2.googleapis.com/token".into(),
                issuer_prefix: "https://accounts.google.com".into(),
                client_id: id,
                client_secret: secret,
            });
        }
        if let (Some(id), Some(secret)) = (
            env("SSO_MICROSOFT_CLIENT_ID"),
            env("SSO_MICROSOFT_CLIENT_SECRET"),
        ) {
            providers.push(Provider {
                id: "microsoft",
                label: "Microsoft",
                authorize_url: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize"
                    .into(),
                token_url: "https://login.microsoftonline.com/common/oauth2/v2.0/token".into(),
                issuer_prefix: "https://login.microsoftonline.com/".into(),
                client_id: id,
                client_secret: secret,
            });
        }
        let callback_base = env("SSO_CALLBACK_BASE");
        if env("SSO_DEV").as_deref() == Some("true") {
            providers.push(Self::dev_provider(
                callback_base.as_deref().unwrap_or_default(),
            ));
        }
        Self {
            providers,
            callback_base,
            exchange: Arc::new(HttpExchange),
        }
    }

    /// Fornitore finto: una pagina chiede l'email e il codice porta le affermazioni in chiaro.
    /// Solo sviluppo e test (`SSO_DEV=true`).
    pub fn dev_provider(callback_base: &str) -> Provider {
        Provider {
            id: "dev",
            label: "Sviluppo",
            authorize_url: format!("{callback_base}/api/sso/dev/authorize"),
            token_url: String::new(),
            issuer_prefix: "dev".into(),
            client_id: "dev".into(),
            client_secret: String::new(),
        }
    }

    pub fn provider(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|p| p.id == id)
    }

    pub fn redirect_uri(&self) -> String {
        format!(
            "{}/api/sso/callback",
            self.callback_base.as_deref().unwrap_or_default()
        )
    }
}

pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Affermazioni dell'`id_token` controllate: emittente, destinatario, nonce, scadenza.
fn check_claims(p: &Provider, claims: &Value, nonce: &str, now: i64) -> Result<Identity, AppError> {
    let iss_ok = claims["iss"]
        .as_str()
        .is_some_and(|i| i.starts_with(&p.issuer_prefix));
    let aud_ok = match &claims["aud"] {
        Value::String(a) => *a == p.client_id,
        Value::Array(list) => list.iter().any(|a| a.as_str() == Some(&p.client_id)),
        _ => false,
    };
    let nonce_ok = claims["nonce"].as_str() == Some(nonce);
    let exp_ok = claims["exp"].as_i64().is_some_and(|e| e > now);
    let subject = claims["sub"].as_str().filter(|s| !s.is_empty());
    // Google dà per verificata anche l'email di un altro dominio, che può aver cambiato mano: vale
    // solo dove la casella è sua (Gmail, o un dominio Workspace, che manda `hd`)
    let theirs = p.id != "google"
        || claims["hd"].as_str().is_some_and(|d| !d.is_empty())
        || claims["email"]
            .as_str()
            .is_some_and(|e| e.to_lowercase().ends_with("@gmail.com"));
    match (iss_ok && aud_ok && nonce_ok && exp_ok, subject) {
        (true, Some(sub)) => Ok(Identity {
            subject: sub.to_owned(),
            email: claims["email"].as_str().map(str::to_lowercase),
            // Microsoft non manda email_verified e accetta account di qualsiasi tenant Entra, dove
            // l'email la sceglie l'amministratore: vale solo con `xms_edov` (dominio dell'email
            // verificato dal tenant), un claim facoltativo da attivare nella registrazione dell'app
            email_verified: (theirs && claims["email_verified"].as_bool().unwrap_or(false))
                || (p.id == "microsoft" && claims["xms_edov"].as_bool() == Some(true)),
        }),
        _ => Err(AppError::SsoFailed),
    }
}

/// Lo stato salvato all'inizio dell'accesso, ritrovato al ritorno dal fornitore.
#[derive(sqlx::FromRow)]
pub struct Pending {
    pub tenant_id: Uuid,
    pub provider: String,
    pub nonce: String,
    pub code_verifier: String,
    pub return_origin: String,
    pub next_path: String,
}

/// Il ritorno dal fornitore: l'indirizzo a cui mandare il browser, già autenticato sul dominio
/// di partenza (o al secondo passaggio, se l'account ha la verifica in due passaggi).
pub async fn login_from_provider(
    state: &AppState,
    pending: &Pending,
    code: Option<String>,
    error: Option<String>,
) -> Result<String, AppError> {
    if error.is_some() {
        return Err(AppError::SsoFailed);
    }
    let code = code.ok_or(AppError::SsoFailed)?;
    let p = state
        .sso
        .provider(&pending.provider)
        .ok_or(AppError::SsoFailed)?;
    let claims = if p.id == "dev" {
        let bytes = URL_SAFE_NO_PAD
            .decode(&code)
            .map_err(|_| AppError::SsoFailed)?;
        serde_json::from_slice(&bytes).map_err(|_| AppError::SsoFailed)?
    } else {
        state
            .sso
            .exchange
            .exchange(
                p.token_url.clone(),
                vec![
                    ("grant_type", "authorization_code".into()),
                    ("code", code),
                    ("redirect_uri", state.sso.redirect_uri()),
                    ("client_id", p.client_id.clone()),
                    ("client_secret", p.client_secret.clone()),
                    ("code_verifier", pending.code_verifier.clone()),
                ],
            )
            .await
            .map_err(|e| {
                tracing::warn!(error = e, provider = p.id, "scambio del codice fallito");
                AppError::SsoFailed
            })?
    };
    let identity = check_claims(
        p,
        &claims,
        &pending.nonce,
        crate::support::time::now_utc().timestamp(),
    )?;

    crate::tenancy::run(pending.tenant_id, async || {
        let two_factor = || db::raw!("totp_enabled_at is not null").alias("two_factor");
        let linked: Option<(Uuid, bool)> = db::table("account_identity as i")
            .join(
                "account as a",
                col("a.tenant_id").eq(col("i.tenant_id")) & col("a.id").eq(col("i.account_id")),
            )
            .select(("a.id", two_factor()))
            .filter(
                col("i.provider").eq(p.id)
                    & col("i.subject").eq(&identity.subject)
                    & col("a.status").eq("active"),
            )
            .first()
            .await?;
        let (account_id, two_factor) = match linked {
            Some(found) => found,
            None => {
                let email = identity
                    .email
                    .as_deref()
                    .filter(|_| identity.email_verified)
                    .ok_or(AppError::SsoNoAccount)?;
                let found: (Uuid, bool) = db::table("account")
                    .select(("id", two_factor()))
                    .filter(db::raw!("lower(email) = {email}") & col("status").eq("active"))
                    .first()
                    .await?
                    .ok_or(AppError::SsoNoAccount)?;
                db::table("account_identity")
                    .insert(values! {
                        account_id: found.0,
                        provider: p.id,
                        subject: &identity.subject,
                        email: email,
                    })
                    .await?;
                found
            }
        };
        let url = if two_factor {
            // il fornitore non sostituisce il codice dell'app: si chiede come dopo la password
            let challenge = crate::actions::two_factor::start_challenge(account_id).await?;
            format!("{}/login?challenge={challenge}", pending.return_origin)
        } else {
            let token = new_token();
            let seconds = HANDOFF_SECONDS;
            db::table("auth_token")
                .insert(values! {
                    account_id: account_id,
                    purpose: "handoff",
                    token_hash: token_hash(&token),
                    expires_at: db::raw!("now() + make_interval(secs => {seconds}::float8)"),
                })
                .await?;
            handoff_url(&pending.return_origin, &token, Some(&pending.next_path))
        };
        Ok(url)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn google() -> Provider {
        Provider {
            id: "google",
            label: "Google",
            authorize_url: String::new(),
            token_url: String::new(),
            issuer_prefix: "https://accounts.google.com".into(),
            client_id: "app".into(),
            client_secret: String::new(),
        }
    }

    #[test]
    fn affermazioni_controllate() {
        let ok = serde_json::json!({"iss": "https://accounts.google.com", "aud": "app", "sub": "123",
            "email": "Anna@Esempio.it", "email_verified": true, "hd": "esempio.it", "nonce": "n", "exp": 2000});
        let id = check_claims(&google(), &ok, "n", 1000).unwrap();
        assert_eq!(
            (id.subject.as_str(), id.email.as_deref(), id.email_verified),
            ("123", Some("anna@esempio.it"), true)
        );
        // un dominio che non è di Google: la casella può aver cambiato mano
        let mut other = ok.clone();
        other["hd"] = Value::Null;
        let id = check_claims(&google(), &other, "n", 1000).unwrap();
        assert!(!id.email_verified);
        for (field, value) in [
            ("aud", "altra-app"),
            ("iss", "https://evil.example"),
            ("nonce", "x"),
        ] {
            let mut bad = ok.clone();
            bad[field] = value.into();
            assert!(check_claims(&google(), &bad, "n", 1000).is_err(), "{field}");
        }
        assert!(check_claims(&google(), &ok, "n", 3000).is_err(), "scaduto");
    }

    #[test]
    fn microsoft_solo_con_dominio_verificato() {
        let p = Provider {
            id: "microsoft",
            issuer_prefix: "https://login.microsoftonline.com/".into(),
            ..google()
        };
        let mut claims = serde_json::json!({"iss": "https://login.microsoftonline.com/t/v2.0",
            "aud": "app", "sub": "1", "email": "admin@ente.it", "nonce": "n", "exp": 2000});
        assert!(
            !check_claims(&p, &claims, "n", 1000).unwrap().email_verified,
            "email scelta da un altro tenant"
        );
        claims["xms_edov"] = true.into();
        assert!(check_claims(&p, &claims, "n", 1000).unwrap().email_verified);
    }

    #[test]
    fn pkce_s256() {
        // esempio della RFC 7636, appendice B
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
