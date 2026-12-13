//! Il consenso a un client MCP, dalla pagina `/autorizza` del frontend dopo il normale accesso:
//! che cosa chiede il client, e la decisione che dà il codice di autorizzazione (PKCE S256).

use crate::http::Query;
use std::collections::BTreeMap;

use axum::http::HeaderMap;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::http::Json;
use laravel::prelude::{Inject, Request};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::actions::domains::url_escape;
use crate::actions::oauth::{AREAS, Level, issuer, level_map, levels};
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};

const CODE_SECONDS: i32 = 60;

/// Parametri della richiesta di autorizzazione, come li riceve la pagina `/autorizza`.
#[laravel::query]
#[derive(Serialize, utoipa::ToSchema, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AuthorizeParams {
    /// Sempre `code`.
    pub response_type: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub code_challenge: String,
    /// Sempre `S256`.
    pub code_challenge_method: String,
    /// `read`, `write` o tutti e due separati da spazio; senza, `read`.
    #[param(nullable)]
    pub scope: Option<String>,
    #[param(nullable)]
    pub state: Option<String>,
    /// RFC 8707: se c'è, è l'indirizzo del server MCP dell'ente.
    #[param(nullable)]
    pub resource: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct AuthorizePreview {
    pub client_name: String,
    /// Dove torna il browser: l'host dell'indirizzo di ritorno.
    pub redirect_host: String,
    /// `read` o `write`: il livello più alto che il client chiede.
    pub scope: String,
    /// Le aree del consenso, nell'ordine in cui mostrarle.
    pub areas: Vec<String>,
}

/// Il client è registrato, l'indirizzo di ritorno è uno dei suoi e PKCE è S256. Restituisce
/// l'id interno del client, il nome e lo scope.
async fn check(p: &AuthorizeParams, iss: &str) -> Result<(Uuid, String, &'static str), AppError> {
    let invalid = |d: &str| AppError::RequestInvalid(d.to_owned());
    let client = crate::actions::data::oauth_authorizations::client(&p.client_id).await?;
    let (id, name, uris) = client.ok_or_else(|| invalid("client_id"))?;
    let uris = uris.0;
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
pub async fn show(
    state: Inject<AppState>,
    _current: CurrentAccount,
    headers: HeaderMap,
    Query(p): Query<AuthorizeParams>,
) -> laravel::Result<Json<AuthorizePreview>> {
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
        areas: AREAS.iter().map(|(a, _)| (*a).to_owned()).collect(),
    }))
}

// `flatten` non c'è negli input di Laravel: si legge dal JSON della richiesta (`store`)
#[derive(Deserialize, utoipa::ToSchema)]
pub struct AuthorizeDecision {
    #[serde(flatten)]
    pub params: AuthorizeParams,
    pub approve: bool,
    /// Il livello concesso in ogni area (`AuthorizePreview.areas`); un'area assente è `none`.
    /// Senza, ogni area al livello chiesto dal client. Mai oltre quello che il client chiede.
    #[serde(default)]
    pub levels: Option<BTreeMap<String, Level>>,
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
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    request: Request,
) -> laravel::Result<Json<AuthorizeRedirect>> {
    crate::http::require_json(request.header("content-type"))?;
    let d: AuthorizeDecision = serde_json::from_value(request.json()?)
        .map_err(|e| AppError::RequestInvalid(e.to_string()))?;
    let iss = issuer(&state, &headers);
    let (client, _, asked) = check(&d.params, &iss).await?;
    let most = if asked == "write" {
        Level::Write
    } else {
        Level::Read
    };
    let given = match &d.levels {
        Some(map) if map.keys().any(|k| !AREAS.iter().any(|(a, _)| a == k)) => {
            return Err(AppError::RequestInvalid("levels".into()).into());
        }
        Some(map) => levels(map).map(|l| l.min(most)),
        None => [most; AREAS.len()],
    };
    // lo scope del token (RFC 6749) dice solo se c'è almeno un'area in scrittura
    let scope = if given.contains(&Level::Write) {
        "write"
    } else {
        "read"
    };
    let p = &d.params;
    let mut query = if d.approve {
        let grant = crate::actions::data::oauth_authorizations::create_grant(
            client,
            current.id,
            scope,
            serde_json::json!(level_map(&given)),
        )
        .await?;
        let code = new_token();
        crate::actions::data::oauth_authorizations::insert_code(
            token_hash(&code),
            grant,
            &p.code_challenge,
            &p.redirect_uri,
            CODE_SECONDS,
        )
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
