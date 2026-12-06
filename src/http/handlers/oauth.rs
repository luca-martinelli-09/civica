//! Autorizzazione OAuth 2.1 per il server MCP (`mcp.rs`): ogni ente è il suo authorization server,
//! con issuer il proprio dominio. Registrazione dinamica dei client pubblici (RFC 7591), codice di
//! autorizzazione con PKCE S256 obbligatorio, token di accesso (1 ora) e di aggiornamento (30
//! giorni, a rotazione) legati a un'autorizzazione dell'account. Nel database solo gli hash.
//!
//! Il consenso si dà dalla pagina `/autorizza` del frontend, dopo il normale accesso.

//!
//! Le rotte standard che i client MCP trovano dai metadati, fuori dal contratto OpenAPI: corpi in
//! form o JSON come vogliono le RFC (`Form` e `Json` di axum) ed errori nel formato di RFC 6749.

use axum::Json;
use axum::extract::Form;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::prelude::Inject;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::actions::oauth::issuer;
use crate::auth::{new_token, token_hash};
use crate::error::AppError;
use crate::models::OauthGrant;
use crate::sql::Fetch as _;
use crate::tenancy::Tenant;

const ACCESS_SECONDS: i32 = 3600;
const REFRESH_DAYS: i32 = 30;

/// RFC 8414.
pub(crate) async fn server_metadata(
    state: Inject<AppState>,
    headers: HeaderMap,
) -> Json<serde_json::Value> {
    let iss = issuer(&state, &headers);
    Json(json!({
        "issuer": iss,
        "authorization_endpoint": format!("{iss}/autorizza"),
        "token_endpoint": format!("{iss}/api/oauth/token"),
        "registration_endpoint": format!("{iss}/api/oauth/register"),
        "revocation_endpoint": format!("{iss}/api/oauth/revoke"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "revocation_endpoint_auth_methods_supported": ["none"],
        "scopes_supported": ["read", "write"],
        "authorization_response_iss_parameter_supported": true,
    }))
}

/// RFC 9728: la risorsa protetta è il server MCP dell'ente.
pub(crate) async fn resource_metadata(
    state: Inject<AppState>,
    headers: HeaderMap,
) -> Json<serde_json::Value> {
    let iss = issuer(&state, &headers);
    Json(json!({
        "resource": format!("{iss}/api/mcp"),
        "authorization_servers": [iss],
        "scopes_supported": ["read", "write"],
        "bearer_methods_supported": ["header"],
    }))
}

/// Errore nel formato di RFC 6749 (`error`, `error_description`).
pub struct OAuthError(StatusCode, &'static str, String);

impl OAuthError {
    fn bad(code: &'static str, description: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, code, description.into())
    }
}

impl laravel::http::IntoResponse for OAuthError {
    fn into_response(self) -> laravel::http::Response {
        laravel::http::Response::new(axum::response::IntoResponse::into_response(self))
    }
}

impl IntoResponse for OAuthError {
    fn into_response(self) -> Response {
        (
            self.0,
            [(header::CACHE_CONTROL, "no-store")],
            Json(json!({ "error": self.1, "error_description": self.2 })),
        )
            .into_response()
    }
}

impl From<AppError> for OAuthError {
    fn from(e: AppError) -> Self {
        tracing::error!(error = %e, "oauth");
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            "server_error",
            String::new(),
        )
    }
}

impl From<laravel::Error> for OAuthError {
    fn from(e: laravel::Error) -> Self {
        AppError::from(e).into()
    }
}

/// Indirizzo di ritorno ammesso: https, oppure http solo sul proprio computer (RFC 8252).
fn redirect_allowed(uri: &str) -> bool {
    if uri.len() > 2000
        || uri.contains('#')
        || uri.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let host_of = |rest: &str| rest.split(['/', '?']).next().unwrap_or_default().to_owned();
    if let Some(rest) = uri.strip_prefix("https://") {
        let host = host_of(rest);
        return !host.is_empty() && !host.contains('@');
    }
    if let Some(rest) = uri.strip_prefix("http://") {
        let host = host_of(rest);
        let name = if host.starts_with('[') {
            host.split_inclusive(']').next().unwrap_or_default()
        } else {
            host.split(':').next().unwrap_or_default()
        };
        return matches!(name, "localhost" | "127.0.0.1" | "[::1]");
    }
    false
}

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub client_name: Option<String>,
    #[serde(default)]
    pub redirect_uris: Vec<String>,
}

/// RFC 7591: chiunque registra un client pubblico; vale solo per questo ente.
pub(crate) async fn register(
    _tenant: Tenant,
    Json(req): Json<RegisterRequest>,
) -> Result<Response, OAuthError> {
    if req.redirect_uris.is_empty()
        || req.redirect_uris.len() > 10
        || !req.redirect_uris.iter().all(|u| redirect_allowed(u))
    {
        return Err(OAuthError::bad(
            "invalid_redirect_uri",
            "https, or http on localhost, without fragment",
        ));
    }
    let name: String = req
        .client_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("MCP")
        .chars()
        .take(100)
        .collect();
    let client_id = format!("gmc_{}", new_token());
    // SQL: `redirect_uris` è un jsonb, che il query builder non lega
    let issued: DateTime<Utc> = crate::sql::query(
        "insert into oauth_client (client_id, client_name, redirect_uris) values ($1, $2, $3) returning created_at at time zone 'UTC'",
    )
    .bind(&client_id)
    .bind(&name)
    .bind(serde_json::json!(req.redirect_uris)).scalar_one()
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "client_id": client_id,
            "client_id_issued_at": issued.timestamp(),
            "client_name": name,
            "redirect_uris": req.redirect_uris,
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        })),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct TokenRequest {
    pub grant_type: String,
    pub client_id: Option<String>,
    pub code: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_verifier: Option<String>,
    pub refresh_token: Option<String>,
}

/// Codice o token di aggiornamento salvato, con la sua autorizzazione.
#[derive(sqlx::FromRow)]
struct Stored {
    used: bool,
    alive: bool,
    grant_id: Uuid,
    scope: String,
    client_id: String,
    redirect_uri: Option<String>,
    code_challenge: Option<String>,
}

/// Token per un codice (con il verificatore PKCE) o per un token di aggiornamento, che si usa una
/// volta sola: riusarlo vuol dire che è stato rubato, e si revoca tutta l'autorizzazione.
pub(crate) async fn token(
    tenant: Tenant,
    Form(req): Form<TokenRequest>,
) -> Result<Response, OAuthError> {
    let client_id = req
        .client_id
        .as_deref()
        .ok_or_else(|| OAuthError::bad("invalid_request", "client_id"))?;
    let (kind, secret) = match req.grant_type.as_str() {
        "authorization_code" => ("code", req.code.as_deref()),
        "refresh_token" => ("refresh", req.refresh_token.as_deref()),
        _ => return Err(OAuthError::bad("unsupported_grant_type", "")),
    };
    let secret = secret.ok_or_else(|| OAuthError::bad("invalid_request", kind))?;
    let invalid = || OAuthError::bad("invalid_grant", "");
    // SQL: il token bloccato (`for update of t`) con autorizzazione e client: due scambi dello
    // stesso codice non passano entrambi
    let row: Option<Stored> = crate::sql::query(
        "select t.used_at is not null as used, t.expires_at > now() and g.revoked_at is null as alive,
                g.id as grant_id, g.scope, c.client_id, t.redirect_uri, t.code_challenge
         from oauth_token t
         join oauth_grant g on g.tenant_id = t.tenant_id and g.id = t.grant_id
         join oauth_client c on c.tenant_id = g.tenant_id and c.id = g.client_id
         where t.token_hash = $1 and t.kind = $2
         for update of t",
    )
    .bind(token_hash(secret))
    .bind(kind).optional()
    .await?;
    let Stored {
        used,
        alive,
        grant_id: grant,
        scope,
        client_id: owner,
        redirect_uri: redirect,
        code_challenge: challenge,
    } = row.ok_or_else(invalid)?;
    if used {
        // un codice usato due volte revoca l'autorizzazione, anche se la risposta è un errore
        crate::tenancy::run(tenant.id, async || revoke_grant(grant).await).await?;
        return Err(invalid());
    }
    if !alive || owner != client_id {
        return Err(invalid());
    }
    if kind == "code" {
        let verifier = req.code_verifier.as_deref().unwrap_or_default();
        let computed = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        if req.redirect_uri != redirect
            || !(43..=128).contains(&verifier.len())
            || Some(computed) != challenge
        {
            return Err(invalid());
        }
    }
    // la riga è bloccata dalla lettura qui sopra
    db::table("oauth_token")
        .filter(col("token_hash").eq(token_hash(secret)))
        .update(values! { used_at: db::raw!("now()") })
        .await?;
    // i token scaduti dell'autorizzazione non servono più
    db::table("oauth_token")
        .filter(col("grant_id").eq(grant) & db::raw!("expires_at < now() - interval '1 day'"))
        .delete()
        .await?;
    let access = format!("gmcp_{}", new_token());
    let refresh = format!("gmcr_{}", new_token());
    let (seconds, days) = (ACCESS_SECONDS, REFRESH_DAYS);
    db::table("oauth_token")
        .insert([
            values! {
                token_hash: token_hash(&access),
                grant_id: grant,
                kind: "access",
                expires_at: db::raw!("now() + make_interval(secs => {seconds}::float8)"),
            },
            values! {
                token_hash: token_hash(&refresh),
                grant_id: grant,
                kind: "refresh",
                expires_at: db::raw!("now() + make_interval(days => {days}::int)"),
            },
        ])
        .await?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "access_token": access,
            "token_type": "Bearer",
            "expires_in": ACCESS_SECONDS,
            "refresh_token": refresh,
            "scope": if scope == "write" { "read write" } else { "read" },
        })),
    )
        .into_response())
}

async fn revoke_grant(grant: Uuid) -> laravel::Result<()> {
    OauthGrant::query()
        .filter(OauthGrant::id.eq(grant) & OauthGrant::revoked_at.is_null())
        .update_values(values! { revoked_at: db::raw!("now()") })
        .await
        .map(|_| ())
}

#[derive(Deserialize)]
pub struct RevokeRequest {
    pub token: String,
}

/// RFC 7009: un token di accesso o di aggiornamento revoca tutta la sua autorizzazione. Risponde
/// sempre 200, anche per un token sconosciuto.
pub(crate) async fn revoke(
    _tenant: Tenant,
    Form(req): Form<RevokeRequest>,
) -> Result<StatusCode, OAuthError> {
    let grant: Option<Uuid> = db::table("oauth_token")
        .filter(
            col("token_hash").eq(token_hash(&req.token)) & col("kind").is_in(["access", "refresh"]),
        )
        .value("grant_id")
        .await?;
    if let Some(grant) = grant {
        revoke_grant(grant).await?;
    }
    Ok(StatusCode::OK)
}

#[cfg(test)]
mod tests {
    use super::redirect_allowed;

    #[test]
    fn ritorni_ammessi() {
        assert!(redirect_allowed("https://claude.ai/api/mcp/auth_callback"));
        assert!(redirect_allowed("http://localhost:33418/callback"));
        assert!(redirect_allowed("http://127.0.0.1/cb"));
        assert!(redirect_allowed("http://[::1]:8080/cb"));
        assert!(!redirect_allowed("http://esempio.it/cb"));
        assert!(!redirect_allowed("http://localhost.esempio.it/cb"));
        assert!(!redirect_allowed("https://a.it/cb#x"));
        assert!(!redirect_allowed("https://utente@a.it/cb"));
        assert!(!redirect_allowed("javascript:alert(1)"));
        assert!(!redirect_allowed("https:///cb"));
    }
}
