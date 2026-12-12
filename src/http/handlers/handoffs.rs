//! Passaggio fra domini dello stesso ente senza rifare l'accesso (token di passaggio monouso,
//! decisione D1).

use crate::http::Valid;
use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use laravel::http::Json;
use laravel::model::{create, update};
use laravel::prelude::Inject;
use laravel::time::{Dates as _, ToSpan as _};
use serde::Serialize;

use crate::AppState;
use crate::actions::domains::{HANDOFF_SECONDS, handoff_url};
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::magic_links::TokenRequest;
use crate::models::{AuthToken, TenantDomain};
use crate::sql::Fetch as _;
use crate::tenancy::{Tenant, host_name, slug_from_host};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct HandoffRequest {
    /// Dominio di arrivo: il sottodominio dell'ente o un suo dominio attivo.
    pub host: String,
    /// Pagina di arrivo (percorso che comincia con `/`), predefinita `/`.
    pub next: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Handoff {
    /// Da aprire entro 60 secondi: la pagina d'arrivo chiede la conferma e apre la sessione.
    pub url: String,
}

/// Passaggio a un altro dominio dello stesso ente senza rifare l'accesso: token monouso di 60 secondi.
#[utoipa::path(post, path = "/auth/handoff", tag = "auth", request_body = HandoffRequest, security(("session" = [])),
    responses((status = 200, body = Handoff), (status = 404, body = ErrorBody, description = "`not_found`: dominio non dell'ente")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(req): Valid<HandoffRequest>,
) -> laravel::Result<Json<Handoff>> {
    let host = host_name(&req.host);
    let same_tenant = slug_from_host(&host, &state.base_domain).as_deref()
        == Some(current.tenant.slug.as_str())
        || TenantDomain::query()
            .filter(TenantDomain::host.eq(&host) & TenantDomain::tenant_id.eq(current.tenant.id))
            .filter(TenantDomain::status.eq("active"))
            .exists()
            .await?;
    if !same_tenant {
        return Err(AppError::NotFound.into());
    }
    let token = new_token();
    create!(AuthToken {
        account_id: current.id,
        purpose: "handoff",
        token_hash: token_hash(&token),
        expires_at: laravel::now().plus(HANDOFF_SECONDS.seconds()),
    })
    .await?;
    let scheme = if state.secure_cookies {
        "https"
    } else {
        "http"
    };
    // la porta del dominio di partenza vale anche per l'arrivo (in sviluppo :5173)
    let port = req
        .host
        .rsplit_once(':')
        .map(|(_, p)| format!(":{p}"))
        .unwrap_or_default();
    let url = handoff_url(
        &format!("{scheme}://{host}{port}"),
        &token,
        req.next.as_deref(),
    );
    Ok(Json(Handoff { url }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct HandoffAccount {
    /// L'account con cui si entrerà: la pagina lo mostra prima di chiedere la conferma.
    pub email: String,
}

/// Arrivo sul dominio: di chi è il token, senza usarlo. La pagina d'arrivo lo mostra e chiede la
/// conferma, così un collegamento di passaggio mandato da altri non fa entrare a sua insaputa.
#[utoipa::path(post, path = "/auth/handoff/check", tag = "auth", request_body = TokenRequest,
    responses((status = 200, body = HandoffAccount),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn check(
    _tenant: Tenant,
    Valid(req): Valid<TokenRequest>,
) -> laravel::Result<Json<HandoffAccount>> {
    // SQL: token usabile col suo account attivo, scadenza confrontata con l'ora del database
    let email: String = crate::sql::query(
        "select a.email from auth_token t
         join account a on a.tenant_id = t.tenant_id and a.id = t.account_id
         where t.token_hash = $1 and t.purpose = 'handoff' and t.used_at is null
           and t.expires_at > now() and a.status = 'active'",
    )
    .bind(token_hash(&req.token))
    .scalar_optional()
    .await?
    .ok_or(AppError::TokenInvalid)?;
    Ok(Json(HandoffAccount { email }))
}

/// Arrivo sul dominio, dopo la conferma: scambia il token con una sessione di questo dominio.
#[utoipa::path(post, path = "/auth/handoff/redeem", tag = "auth", request_body = TokenRequest,
    responses((status = 204, description = "Accesso riuscito, cookie di sessione impostato"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn redeem(
    _tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    Valid(req): Valid<TokenRequest>,
) -> laravel::Result<(CookieJar, StatusCode)> {
    let hash = token_hash(&req.token);
    let handoff = || {
        AuthToken::query()
            .filter(AuthToken::token_hash.eq(&hash))
            .filter(AuthToken::purpose.eq("handoff"))
    };
    // si segna usato nella stessa istruzione che lo controlla: vale una volta sola
    let usable = handoff()
        .filter(AuthToken::used_at.is_null())
        .filter(AuthToken::expires_at.is_future());
    if update!(usable {
        used_at: laravel::now()
    })
    .await?
        == 0
    {
        return Err(AppError::TokenInvalid.into());
    }
    let account_id = handoff()
        .value(AuthToken::account_id)
        .await?
        .ok_or(AppError::TokenInvalid)?;
    crate::auth::log_in(&auth, account_id).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}
