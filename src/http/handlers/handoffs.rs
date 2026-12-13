//! Passaggio fra domini dello stesso ente senza rifare l'accesso (token di passaggio monouso,
//! decisione D1).

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::create;
use laravel::prelude::Inject;
use laravel::time::{Dates as _, ToSpan as _};
use serde::Serialize;

use crate::AppState;
use crate::actions::domains::{HANDOFF_SECONDS, handoff_url};
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::models::{AuthToken, TenantDomain};
use crate::tenancy::{host_name, slug_from_host};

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
