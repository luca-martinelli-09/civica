//! Accesso con Google e Microsoft (OpenID Connect, codice con PKCE). Il fornitore richiama un solo
//! indirizzo della piattaforma (`SSO_CALLBACK_BASE`), che riconosce l'ente dallo stato salvato e
//! passa al dominio di partenza con il token di passaggio (decisione D1). Un'identità esterna
//! vale solo nell'ente in cui è collegata; la prima volta si collega all'account attivo con la
//! stessa email, se il fornitore la dichiara verificata.

use crate::sql::Fetch as _;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::State;
use axum::Form;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use axum::response::{Html, IntoResponse, Redirect, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::db::{self, col, values};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::actions::domains::{HANDOFF_SECONDS, safe_next, url_escape};
use crate::auth::{new_token, token_hash};
use crate::error::AppError;
use crate::recovery::origin;
use crate::tenancy::Tenant;

pub struct Provider {
    pub id: &'static str,
    pub label: &'static str,
    authorize_url: String,
    token_url: String,
    /// L'emittente del token deve cominciare così (Microsoft ne ha uno per ogni organizzazione).
    issuer_prefix: String,
    client_id: String,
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

#[derive(Default)]
pub struct HttpExchange(reqwest::Client);

impl CodeExchange for HttpExchange {
    fn exchange(&self, token_url: String, form: Vec<(&'static str, String)>) -> ExchangeFuture {
        let client = self.0.clone();
        Box::pin(async move {
            let res: Value = client
                .post(token_url)
                .form(&form)
                .send()
                .await
                .map_err(|e| e.to_string())?
                .json()
                .await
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
            exchange: Arc::new(HttpExchange(reqwest::Client::new())),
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

    fn provider(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|p| p.id == id)
    }

    fn redirect_uri(&self) -> String {
        format!(
            "{}/api/sso/callback",
            self.callback_base.as_deref().unwrap_or_default()
        )
    }
}

fn pkce_challenge(verifier: &str) -> String {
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
    match (iss_ok && aud_ok && nonce_ok && exp_ok, subject) {
        (true, Some(sub)) => Ok(Identity {
            subject: sub.to_owned(),
            email: claims["email"].as_str().map(str::to_lowercase),
            // Microsoft non manda email_verified e accetta account di qualsiasi tenant Entra, dove
            // l'email la sceglie l'amministratore: vale solo con `xms_edov` (dominio dell'email
            // verificato dal tenant), un claim facoltativo da attivare nella registrazione dell'app
            email_verified: claims["email_verified"].as_bool().unwrap_or(false)
                || (p.id == "microsoft" && claims["xms_edov"].as_bool() == Some(true)),
        }),
        _ => Err(AppError::SsoFailed),
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SsoProvider {
    pub id: String,
    pub label: String,
}

/// Fornitori di accesso attivi, per i pulsanti della pagina di accesso.
#[utoipa::path(get, path = "/auth/sso/providers", tag = "auth",
    responses((status = 200, body = Vec<SsoProvider>)))]
pub async fn providers(
    State(state): State<AppState>,
    _tenant: Tenant,
) -> axum::Json<Vec<SsoProvider>> {
    axum::Json(
        state
            .sso
            .providers
            .iter()
            .map(|p| SsoProvider {
                id: p.id.into(),
                label: p.label.into(),
            })
            .collect(),
    )
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StartQuery {
    /// Pagina a cui tornare dopo l'accesso (solo percorsi di questo sito).
    pub next: Option<String>,
}

/// Comincia l'accesso: porta alla pagina del fornitore.
#[utoipa::path(get, path = "/auth/sso/{provider}/start", tag = "auth",
    params(("provider" = String, Path), StartQuery),
    responses((status = 303, description = "Alla pagina del fornitore"),
              (status = 404, body = crate::error::ErrorBody, description = "`not_found`: fornitore non attivo")))]
pub async fn start(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Path(provider): Path<String>,
    Query(q): Query<StartQuery>,
) -> Result<Redirect, AppError> {
    let p = state.sso.provider(&provider).ok_or(AppError::NotFound)?;
    let (state_token, nonce, verifier) = (new_token(), new_token(), new_token());
    db::table("platform.sso_state")
        .filter(db::raw!("expires_at < now()"))
        .delete()
        .await?;
    db::table("platform.sso_state")
        .insert(values! {
            state_hash: token_hash(&state_token),
            tenant_id: tenant.id,
            provider: p.id,
            nonce: &nonce,
            code_verifier: &verifier,
            return_origin: origin(&headers, state.secure_cookies),
            next_path: safe_next(q.next.as_deref()),
        })
        .await?;
    let url = format!(
        "{}?response_type=code&scope=openid%20email%20profile&client_id={}&redirect_uri={}&state={state_token}&nonce={nonce}&code_challenge={}&code_challenge_method=S256&prompt=select_account",
        p.authorize_url,
        url_escape(&p.client_id),
        url_escape(&state.sso.redirect_uri()),
        pkce_challenge(&verifier),
    );
    Ok(Redirect::to(&url))
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CallbackQuery {
    pub state: Option<String>,
    pub code: Option<String>,
    /// Il fornitore segnala un errore (es. l'utente ha annullato).
    pub error: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Pending {
    tenant_id: Uuid,
    provider: String,
    nonce: String,
    code_verifier: String,
    return_origin: String,
    next_path: String,
}

/// Ritorno dal fornitore, sull'indirizzo della piattaforma: identifica l'account nell'ente e
/// passa al dominio di partenza già autenticati (o al secondo passaggio, se l'account ha la
/// verifica in due passaggi). Gli errori tornano alla pagina di accesso come `?sso=<codice>`.
#[utoipa::path(get, path = "/sso/callback", tag = "auth", params(CallbackQuery),
    responses((status = 303, description = "Al dominio dell'ente")))]
pub async fn callback(
    State(state): State<AppState>,
    Query(q): Query<CallbackQuery>,
) -> Result<Response, AppError> {
    let Some(state_token) = q.state else {
        return Err(AppError::SsoFailed);
    };
    // SQL: `delete … returning`: lo stato si consuma nella stessa istruzione che lo legge
    let pending: Pending = crate::sql::query(
        "delete from platform.sso_state where state_hash = $1 and expires_at > now()
         returning tenant_id, provider, nonce, code_verifier, return_origin, next_path",
    )
    .bind(token_hash(&state_token))
    .optional()
    .await?
    .ok_or(AppError::SsoFailed)?;
    let back = |code: &str| {
        Redirect::to(&format!(
            "{}/login?sso={}",
            pending.return_origin,
            url_escape(code)
        ))
        .into_response()
    };
    match login_from_provider(&state, &pending, q.code, q.error).await {
        Ok(url) => Ok(Redirect::to(&url).into_response()),
        Err(e @ (AppError::SsoFailed | AppError::SsoNoAccount)) => Ok(back(e.code())),
        Err(e) => Err(e),
    }
}

async fn login_from_provider(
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
    let identity = check_claims(p, &claims, &pending.nonce, chrono::Utc::now().timestamp())?;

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
            format!(
                "{}/api/auth/handoff?token={token}&next={}",
                pending.return_origin,
                url_escape(&pending.next_path)
            )
        };
        Ok(url)
    })
    .await
}

// ───────────────────────── Fornitore finto di sviluppo ─────────────────────────

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DevAuthorize {
    pub state: String,
    pub nonce: String,
    pub redirect_uri: String,
}

/// Pagina del fornitore finto: si sceglie l'email con cui "accedere". Solo con `SSO_DEV=true`.
#[utoipa::path(get, path = "/sso/dev/authorize", tag = "auth", params(DevAuthorize),
    responses((status = 200, description = "Modulo HTML"), (status = 404, description = "Fornitore finto spento")))]
pub async fn dev_form(
    State(state): State<AppState>,
    Query(q): Query<DevAuthorize>,
) -> Result<Html<String>, AppError> {
    state.sso.provider("dev").ok_or(AppError::NotFound)?;
    let attr = |s: &str| {
        s.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
    };
    Ok(Html(format!(
        r#"<!doctype html><meta charset="utf-8"><title>Fornitore di sviluppo</title>
<form method="post" style="font-family:sans-serif;max-width:24rem;margin:4rem auto;display:grid;gap:.75rem">
<h1 style="font-size:1.2rem">Fornitore di accesso finto (solo sviluppo)</h1>
<label>Email <input name="email" type="email" required autofocus style="width:100%"></label>
<input type="hidden" name="state" value="{}"><input type="hidden" name="nonce" value="{}">
<input type="hidden" name="redirect_uri" value="{}">
<button>Accedi</button></form>"#,
        attr(&q.state),
        attr(&q.nonce),
        attr(&q.redirect_uri)
    )))
}

#[derive(Deserialize)]
pub struct DevLogin {
    email: String,
    state: String,
    nonce: String,
    redirect_uri: String,
}

/// Il fornitore finto risponde con un codice che contiene le affermazioni in chiaro.
pub async fn dev_login(
    State(state): State<AppState>,
    Form(f): Form<DevLogin>,
) -> Result<Redirect, AppError> {
    state.sso.provider("dev").ok_or(AppError::NotFound)?;
    if f.redirect_uri != state.sso.redirect_uri() {
        return Err(AppError::SsoFailed);
    }
    let email = f.email.trim().to_lowercase();
    let claims = serde_json::json!({
        "iss": "dev", "aud": "dev", "sub": format!("dev:{email}"), "email": email,
        "email_verified": true, "nonce": f.nonce, "exp": chrono::Utc::now().timestamp() + 300,
    });
    let code = URL_SAFE_NO_PAD.encode(claims.to_string());
    Ok(Redirect::to(&format!(
        "{}?state={}&code={code}",
        f.redirect_uri,
        url_escape(&f.state)
    )))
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
            "email": "Anna@Esempio.it", "email_verified": true, "nonce": "n", "exp": 2000});
        let id = check_claims(&google(), &ok, "n", 1000).unwrap();
        assert_eq!(
            (id.subject.as_str(), id.email.as_deref(), id.email_verified),
            ("123", Some("anna@esempio.it"), true)
        );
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
