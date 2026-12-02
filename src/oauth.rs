//! Autorizzazione OAuth 2.1 per il server MCP (`mcp.rs`): ogni ente è il suo authorization server,
//! con issuer il proprio dominio. Registrazione dinamica dei client pubblici (RFC 7591), codice di
//! autorizzazione con PKCE S256 obbligatorio, token di accesso (1 ora) e di aggiornamento (30
//! giorni, a rotazione) legati a un'autorizzazione dell'account. Nel database solo gli hash.
//!
//! Il consenso si dà dalla pagina `/autorizza` del frontend, dopo il normale accesso.

use crate::State;
use crate::sql::Fetch as _;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use axum::{Form, Json};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::model::create;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::actions::domains::url_escape;
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::models::OauthGrant;
use crate::tenancy::Tenant;

const ACCESS_SECONDS: i32 = 3600;
const REFRESH_DAYS: i32 = 30;
const CODE_SECONDS: i32 = 60;

/// `https://<dominio dell'ente>`: l'issuer, e la base degli indirizzi nei metadati.
pub(crate) fn issuer(state: &AppState, headers: &HeaderMap) -> String {
    crate::recovery::origin(headers, state.secure_cookies)
}

// Rotte fuori dal contratto OpenAPI (registrate in routes.rs): quelle standard che i client MCP trovano dai metadati.

/// RFC 8414.
pub(crate) async fn server_metadata(
    State(state): State<AppState>,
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
    State(state): State<AppState>,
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
    // SQL: `redirect_uris` è un `text[]`, che il query builder non lega
    let issued: DateTime<Utc> = crate::sql::query(
        "insert into oauth_client (client_id, client_name, redirect_uris) values ($1, $2, $3) returning created_at",
    )
    .bind(&client_id)
    .bind(&name)
    .bind(&req.redirect_uris).scalar_one()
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

/// Parametri della richiesta di autorizzazione, come li riceve la pagina `/autorizza`.
#[derive(Deserialize, Serialize, utoipa::ToSchema, utoipa::IntoParams)]
pub struct AuthorizeParams {
    /// Sempre `code`.
    pub response_type: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub code_challenge: String,
    /// Sempre `S256`.
    pub code_challenge_method: String,
    /// `read`, `write` o tutti e due separati da spazio; senza, `read`.
    pub scope: Option<String>,
    pub state: Option<String>,
    /// RFC 8707: se c'è, è l'indirizzo del server MCP dell'ente.
    pub resource: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct AuthorizePreview {
    pub client_name: String,
    /// Dove torna il browser: l'host dell'indirizzo di ritorno.
    pub redirect_host: String,
    /// `read` o `write`.
    pub scope: String,
}

/// Il client è registrato, l'indirizzo di ritorno è uno dei suoi e PKCE è S256. Restituisce
/// l'id interno del client, il nome e lo scope.
async fn check(p: &AuthorizeParams, iss: &str) -> Result<(Uuid, String, &'static str), AppError> {
    let invalid = |d: &str| AppError::RequestInvalid(d.to_owned());
    // SQL: legge il `text[]` degli indirizzi di ritorno
    let client: Option<(Uuid, String, Vec<String>)> = crate::sql::query(
        "select id, client_name, redirect_uris from oauth_client where client_id = $1",
    )
    .bind(&p.client_id)
    .optional()
    .await?;
    let (id, name, uris) = client.ok_or_else(|| invalid("client_id"))?;
    if !uris.contains(&p.redirect_uri) {
        return Err(invalid("redirect_uri"));
    }
    if p.response_type != "code" {
        return Err(invalid("response_type"));
    }
    // 43 caratteri: SHA-256 in base64url senza padding
    if p.code_challenge_method != "S256"
        || p.code_challenge.len() != 43
        || URL_SAFE_NO_PAD.decode(&p.code_challenge).is_err()
    {
        return Err(invalid("code_challenge"));
    }
    if p.resource
        .as_deref()
        .is_some_and(|r| r.trim_end_matches('/') != format!("{iss}/api/mcp"))
    {
        return Err(invalid("resource"));
    }
    let words: Vec<&str> = p
        .scope
        .as_deref()
        .unwrap_or("read")
        .split_whitespace()
        .collect();
    if words.is_empty() || words.iter().any(|w| !matches!(*w, "read" | "write")) {
        return Err(invalid("scope"));
    }
    let scope = if words.contains(&"write") {
        "write"
    } else {
        "read"
    };
    Ok((id, name, scope))
}

/// Che cosa chiede il client, per la pagina di consenso. Va fatto l'accesso.
#[utoipa::path(get, path = "/oauth/authorize", tag = "auth", params(AuthorizeParams), security(("session" = [])),
    responses((status = 200, body = AuthorizePreview),
              (status = 400, body = ErrorBody, description = "`request.invalid`: client, ritorno, PKCE, scope o risorsa non validi"),
              (status = 401, body = ErrorBody)))]
pub async fn preview(
    State(state): State<AppState>,
    _current: CurrentAccount,
    headers: HeaderMap,
    Query(p): Query<AuthorizeParams>,
) -> Result<Json<AuthorizePreview>, AppError> {
    let (_, client_name, scope) = check(&p, &issuer(&state, &headers)).await?;
    let redirect_host = p
        .redirect_uri
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?']).next().unwrap_or_default().to_owned())
        .unwrap_or_default();
    Ok(Json(AuthorizePreview {
        client_name,
        redirect_host,
        scope: scope.into(),
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AuthorizeDecision {
    #[serde(flatten)]
    pub params: AuthorizeParams,
    pub approve: bool,
    /// Chi accede concede meno di quanto chiesto: solo lettura anche se il client chiede `write`.
    #[serde(default)]
    pub read_only: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct AuthorizeRedirect {
    /// Indirizzo di ritorno del client, con `code` oppure `error=access_denied`.
    pub redirect_to: String,
}

/// Concede o nega l'accesso al client; restituisce dove mandare il browser.
#[utoipa::path(post, path = "/oauth/authorize", tag = "auth", request_body = AuthorizeDecision, security(("session" = [])),
    responses((status = 200, body = AuthorizeRedirect),
              (status = 400, body = ErrorBody, description = "`request.invalid`"),
              (status = 401, body = ErrorBody)))]
pub async fn decide(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Json(d): Json<AuthorizeDecision>,
) -> Result<Json<AuthorizeRedirect>, AppError> {
    let iss = issuer(&state, &headers);
    // gli operatori della piattaforma non autorizzano client a nome dell'account
    if current.operator_id.is_some() {
        return Err(AppError::Forbidden("oauth.authorize"));
    }
    let (client, _, asked) = check(&d.params, &iss).await?;
    let scope = if d.read_only { "read" } else { asked };
    let p = &d.params;
    let mut query = if d.approve {
        let grant = create!(OauthGrant {
            client_id: client,
            account_id: current.id,
            scope: scope,
        })
        .await?
        .id;
        let code = new_token();
        let seconds = CODE_SECONDS;
        db::table("oauth_token")
            .insert(values! {
                token_hash: token_hash(&code),
                grant_id: grant,
                kind: "code",
                code_challenge: &p.code_challenge,
                redirect_uri: &p.redirect_uri,
                expires_at: db::raw!("now() + make_interval(secs => {seconds}::float8)"),
            })
            .await?;
        format!("code={code}")
    } else {
        "error=access_denied".to_owned()
    };
    if let Some(s) = &p.state {
        query.push_str(&format!("&state={}", url_escape(s)));
    }
    query.push_str(&format!("&iss={}", url_escape(&iss)));
    let sep = if p.redirect_uri.contains('?') {
        '&'
    } else {
        '?'
    };
    Ok(Json(AuthorizeRedirect {
        redirect_to: format!("{}{sep}{query}", p.redirect_uri),
    }))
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

/// Autorizzazione valida per un token di accesso.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grant {
    pub id: Uuid,
    pub account_id: Uuid,
    pub write: bool,
}

/// L'autorizzazione del token di accesso, se il token è valido e l'account attivo.
pub(crate) async fn bearer(token: &str) -> laravel::Result<Option<Grant>> {
    // SQL: `update … from … returning`: token valido, autorizzazione e account attivi in una sola
    // istruzione, che segna anche l'uso
    let row: Option<(Uuid, Uuid, bool)> = crate::sql::query(
        "update oauth_grant g set last_used_at = now()
         from oauth_token t, account a
         where t.token_hash = $1 and t.kind = 'access' and t.expires_at > now()
           and g.tenant_id = t.tenant_id and g.id = t.grant_id and g.revoked_at is null
           and a.tenant_id = g.tenant_id and a.id = g.account_id and a.status = 'active'
         returning g.id, g.account_id, g.scope = 'write'",
    )
    .bind(token_hash(token))
    .optional()
    .await?;
    Ok(row.map(|(id, account_id, write)| Grant {
        id,
        account_id,
        write,
    }))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ConnectedApp {
    pub id: Uuid,
    pub client_name: String,
    /// `read` o `write`.
    pub scope: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}

/// I client MCP autorizzati dall'account e non revocati.
#[utoipa::path(get, path = "/oauth/grants", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Vec<ConnectedApp>), (status = 401, body = ErrorBody)))]
pub async fn grants(current: CurrentAccount) -> Result<Json<Vec<ConnectedApp>>, AppError> {
    // SQL: il nome del client da un'altra tabella, date chrono del contratto
    let rows = crate::sql::query(
        "select g.id, c.client_name, g.scope, g.created_at, g.last_used_at
         from oauth_grant g join oauth_client c on c.tenant_id = g.tenant_id and c.id = g.client_id
         where g.account_id = $1 and g.revoked_at is null
         order by g.created_at desc",
    )
    .bind(current.id)
    .all()
    .await?;
    Ok(Json(rows))
}

/// Revoca un client autorizzato: i suoi token smettono subito di valere.
#[utoipa::path(delete, path = "/oauth/grants/{grant}", tag = "auth", params(("grant" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn revoke_app(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let done = OauthGrant::query()
        .filter(
            OauthGrant::id.eq(id)
                & OauthGrant::account_id.eq(current.id)
                & OauthGrant::revoked_at.is_null(),
        )
        .update_values(values! { revoked_at: db::raw!("now()") })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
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
