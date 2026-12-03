//! Passaggio fra domini dello stesso ente senza rifare l'accesso (token di passaggio monouso,
//! decisione D1).

use crate::http::Query;
use crate::http::Valid;
use axum::http::header;
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::CookieJar;
use laravel::http::Json;
use laravel::model::{create, update};
use laravel::prelude::Inject;
use laravel::time::{Dates as _, ToSpan as _};
use serde::Serialize;

use crate::AppState;
use crate::actions::domains::{HANDOFF_SECONDS, safe_next, url_escape};
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::models::{AuthToken, TenantDomain};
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
    /// Da aprire entro 60 secondi: apre la sessione sul dominio di arrivo.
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
    let next = safe_next(req.next.as_deref());
    let url = format!(
        "{scheme}://{host}{port}/api/auth/handoff?token={token}&next={}",
        url_escape(&next)
    );
    Ok(Json(Handoff { url }))
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HandoffRedeem {
    pub token: String,
    pub next: Option<String>,
}

/// Arrivo sul dominio: scambia il token con una sessione di questo dominio e porta alla pagina.
#[utoipa::path(get, path = "/auth/handoff", tag = "auth", params(HandoffRedeem),
    responses((status = 303, description = "Sessione aperta, reindirizzamento alla pagina"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn redeem(
    _tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    Query(q): Query<HandoffRedeem>,
) -> laravel::Result<Response> {
    let hash = token_hash(&q.token);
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
    let mut response = (jar, Redirect::to(&safe_next(q.next.as_deref()))).into_response();
    // il token nell'indirizzo non deve finire nei log di altri siti
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        "no-referrer".parse().expect("valore fisso"),
    );
    Ok(response)
}
