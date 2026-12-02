//! Domini propri dell'ente (analisi §13.13): aggiunta, verifica di proprietà con un record TXT,
//! controllo per i certificati del proxy, e passaggio fra domini dello stesso ente senza rifare
//! l'accesso (token di passaggio monouso, decisione D1).

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};
use laravel::time::{Dates as _, ToSpan as _};

use crate::AppState;
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::models::{AuthToken, TenantDomain, TenantDomainPolicy};
use crate::support::time::to_utc;
use crate::tenancy::{Tenant, host_name, slug_from_host};

/// Nome del record TXT di verifica: `_verifica.<host>`.
pub const TXT_PREFIX: &str = "_verifica.";
pub(crate) const HANDOFF_SECONDS: i32 = 60;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Domain {
    pub host: String,
    /// `pending`, `active`, `failed`, `disabled`.
    pub status: String,
    /// Valore da pubblicare nel record TXT `_verifica.<host>`.
    pub verification_token: String,
    pub is_primary: bool,
    pub allow_backoffice: bool,
    pub verified_at: Option<chrono::DateTime<chrono::Utc>>,
    pub last_checked_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct DomainList {
    pub items: Vec<Domain>,
    /// Destinazione del CNAME da configurare per ogni dominio (es. `domini.piattaforma.it`).
    pub cname_target: Option<String>,
}

const COLUMNS: &str =
    "host, status, verification_token, is_primary, allow_backoffice, verified_at, last_checked_at";

impl From<TenantDomain> for Domain {
    fn from(d: TenantDomain) -> Self {
        Self {
            host: d.host,
            status: d.status,
            verification_token: d.verification_token,
            is_primary: d.is_primary,
            allow_backoffice: d.allow_backoffice,
            verified_at: d.verified_at.map(to_utc),
            last_checked_at: d.last_checked_at.map(to_utc),
        }
    }
}

/// Domini propri dell'ente. Permesso `domain.manage`.
#[utoipa::path(get, path = "/domains", tag = "domains", security(("session" = [])),
    responses((status = 200, body = DomainList), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<DomainList>, AppError> {
    current.authorize(TenantDomainPolicy::manage, ()).await?;
    let items = TenantDomain::query()
        .filter(TenantDomain::tenant_id.eq(current.tenant.id))
        .order_by(TenantDomain::is_primary.desc())
        .order_by(TenantDomain::host)
        .get()
        .await?;
    Ok(Json(DomainList {
        items: items.into_iter().map(Domain::from).collect(),
        cname_target: state.cname_target.as_deref().map(str::to_owned),
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NewDomain {
    /// Es. `iscrizioni.esempio.it`.
    pub host: String,
}

/// Nome host valido per un dominio proprio: minuscolo, almeno due etichette, non un sottodominio
/// diretto della piattaforma (quelli sono gli enti stessi).
fn valid_host(host: &str, base_domain: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let label_ok = |l: &str| {
        (1..=63).contains(&l.len())
            && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !l.starts_with('-')
            && !l.ends_with('-')
    };
    let labels: Vec<&str> = host.split('.').collect();
    (labels.len() >= 2
        && host.len() <= 253
        && labels.iter().all(|l| label_ok(l))
        && host != base_domain
        && slug_from_host(&host, base_domain).is_none())
    .then_some(host)
}

/// Aggiunge un dominio in verifica. Un dominio attivo di un altro ente non si può prendere; uno non
/// attivo sì, con un nuovo codice: un record dimenticato non basta a tenerlo (§13.13).
#[utoipa::path(post, path = "/domains", tag = "domains", request_body = NewDomain, security(("session" = [])),
    responses((status = 201, body = Domain),
              (status = 400, body = ErrorBody, description = "`domain.invalid`"),
              (status = 409, body = ErrorBody, description = "`domain.taken`")))]
pub async fn add(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(req): Json<NewDomain>,
) -> Result<(StatusCode, Json<Domain>), AppError> {
    let host = valid_host(&req.host, &state.base_domain).ok_or(AppError::DomainInvalid)?;
    current.authorize(TenantDomainPolicy::manage, ()).await?;
    // SQL: upsert che riprende il dominio solo se non è attivo per un altro ente (`where`)
    let domain = crate::sql::query_built(&format!(
        "insert into platform.tenant_domain (host, tenant_id, verification_token) values ($1, $2, $3)
         on conflict (host) do update
            set tenant_id = excluded.tenant_id, verification_token = excluded.verification_token,
                status = 'pending', verified_at = null, last_checked_at = null, is_primary = false
            where platform.tenant_domain.status <> 'active' or platform.tenant_domain.tenant_id = excluded.tenant_id
         returning {COLUMNS}"
    ))
    .bind(&host)
    .bind(current.tenant.id)
    .bind(format!("gestionale-verifica={}", &new_token()[..32])).optional::<Domain>()
    .await?
    .ok_or(AppError::DomainTaken)?;
    Ok((StatusCode::CREATED, Json(domain)))
}

async fn own_domain(tenant_id: Uuid, host: &str) -> Result<TenantDomain, AppError> {
    TenantDomain::query()
        .filter(TenantDomain::host.eq(host.to_ascii_lowercase()))
        .filter(TenantDomain::tenant_id.eq(tenant_id))
        .first()
        .await?
        .ok_or(AppError::NotFound)
}

/// Controlla il record TXT `_verifica.<host>`: se contiene il codice, il dominio si attiva.
/// Il primo dominio attivo diventa il principale.
#[utoipa::path(post, path = "/domains/{host}/verify", tag = "domains", params(("host" = String, Path)),
    security(("session" = [])),
    responses((status = 200, body = Domain),
              (status = 400, body = ErrorBody, description = "`domain.verification_failed`: record TXT assente o diverso"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn verify(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(host): Path<String>,
) -> Result<Json<Domain>, AppError> {
    current.authorize(TenantDomainPolicy::manage, ()).await?;
    let mut domain = own_domain(current.tenant.id, &host).await?;
    let records = state
        .dns
        .txt(format!("{TXT_PREFIX}{}", domain.host))
        .await
        .map_err(|e| AppError::Internal(format!("DNS: {e}")))?;
    let found = records
        .iter()
        .any(|r| r.trim() == domain.verification_token);
    // il primo dominio attivo diventa il principale, nella stessa istruzione che lo segna
    let (tenant, host) = (current.tenant.id, domain.host.clone());
    let verified_at = if found {
        db::raw!("now()")
    } else {
        db::raw!("verified_at")
    };
    domain
        .update_values(values! {
            last_checked_at: db::raw!("now()"),
            status: if found { "active" } else { "failed" },
            verified_at: verified_at,
            is_primary: db::raw!(
                "{found} and not exists (select 1 from platform.tenant_domain p
                                         where p.tenant_id = {tenant} and p.is_primary and p.host <> {host})"
            ),
        })
        .await?;
    let domain = Domain::from(domain);
    if found {
        Ok(Json(domain))
    } else {
        Err(AppError::DomainVerificationFailed)
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DomainUpdate {
    /// Il back-office si apre anche da questo dominio, non solo dal sottodominio della piattaforma.
    pub allow_backoffice: bool,
}

/// Impostazioni di un dominio dell'ente.
#[utoipa::path(patch, path = "/domains/{host}", tag = "domains", params(("host" = String, Path)),
    request_body = DomainUpdate, security(("session" = [])),
    responses((status = 200, body = Domain), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Path(host): Path<String>,
    Json(req): Json<DomainUpdate>,
) -> Result<Json<Domain>, AppError> {
    current.authorize(TenantDomainPolicy::manage, ()).await?;
    let mut domain = own_domain(current.tenant.id, &host).await?;
    update!(domain {
        allow_backoffice: req.allow_backoffice,
    })
    .await?;
    Ok(Json(Domain::from(domain)))
}

/// Ente del dominio, per le pagine pubbliche e la pagina d'arrivo.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Site {
    pub name: String,
    /// Il back-office si apre da questo dominio.
    pub backoffice: bool,
    /// Dominio da cui si apre sempre il back-office (sottodominio della piattaforma), senza porta.
    pub backoffice_host: String,
    /// Le famiglie si registrano da sole dal portale.
    pub family_signup: bool,
}

/// Ente del dominio della richiesta. Pubblico.
#[utoipa::path(get, path = "/site", tag = "domains",
    responses((status = 200, body = Site), (status = 404, body = ErrorBody, description = "`tenant.not_found`")))]
pub async fn site(State(state): State<AppState>, tenant: Tenant) -> Json<Site> {
    Json(Site {
        backoffice_host: format!("{}.{}", tenant.slug, state.base_domain),
        name: tenant.name,
        backoffice: tenant.backoffice,
        family_signup: tenant.family_signup,
    })
}

/// Toglie il dominio: torna libero, ma un altro ente dovrà verificarlo di nuovo.
#[utoipa::path(delete, path = "/domains/{host}", tag = "domains", params(("host" = String, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn remove(
    current: CurrentAccount,
    Path(host): Path<String>,
) -> Result<StatusCode, AppError> {
    current.authorize(TenantDomainPolicy::manage, ()).await?;
    let removed = TenantDomain::query()
        .filter(TenantDomain::host.eq(host.to_ascii_lowercase()))
        .filter(TenantDomain::tenant_id.eq(current.tenant.id))
        .delete()
        .await?;
    if removed == 0 {
        Err(AppError::NotFound)
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TlsAsk {
    pub domain: String,
}

/// Per il proxy (es. Caddy `on_demand_tls ask`): 200 solo per domini attivi o sottodomini di enti
/// esistenti, così nessuno fa emettere certificati per nomi a caso.
#[utoipa::path(get, path = "/tls-ask", tag = "domains", params(TlsAsk),
    responses((status = 200, description = "Certificato ammesso"), (status = 404, description = "Dominio sconosciuto")))]
pub async fn tls_ask(
    State(state): State<AppState>,
    Query(q): Query<TlsAsk>,
) -> Result<StatusCode, AppError> {
    let host = host_name(&q.domain);
    let known = TenantDomain::query()
        .filter(TenantDomain::host.eq(&host) & TenantDomain::status.eq("active"))
        .exists()
        .await?
        || db::table("platform.tenant")
            .filter(col("slug").eq(slug_from_host(&host, &state.base_domain)))
            .exists()
            .await?;
    Ok(if known {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    })
}

#[derive(Deserialize, utoipa::ToSchema)]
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

pub(crate) fn safe_next(next: Option<&str>) -> String {
    match next {
        // solo percorsi locali: niente `//altro.sito` né `/\altro.sito`, e niente `\` o caratteri
        // di controllo che il browser toglie (`/<tab>/altro.sito` diventerebbe `//altro.sito`)
        Some(p)
            if p.starts_with('/')
                && !p.starts_with("//")
                && !p.chars().any(|c| c == '\\' || c.is_control()) =>
        {
            p.to_owned()
        }
        _ => "/".to_owned(),
    }
}

/// Passaggio a un altro dominio dello stesso ente senza rifare l'accesso: token monouso di 60 secondi.
#[utoipa::path(post, path = "/auth/handoff", tag = "auth", request_body = HandoffRequest, security(("session" = [])),
    responses((status = 200, body = Handoff), (status = 404, body = ErrorBody, description = "`not_found`: dominio non dell'ente")))]
pub async fn handoff(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(req): Json<HandoffRequest>,
) -> Result<Json<Handoff>, AppError> {
    let host = host_name(&req.host);
    let same_tenant = slug_from_host(&host, &state.base_domain).as_deref()
        == Some(current.tenant.slug.as_str())
        || TenantDomain::query()
            .filter(TenantDomain::host.eq(&host) & TenantDomain::tenant_id.eq(current.tenant.id))
            .filter(TenantDomain::status.eq("active"))
            .exists()
            .await?;
    if !same_tenant {
        return Err(AppError::NotFound);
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

pub(crate) fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HandoffRedeem {
    pub token: String,
    pub next: Option<String>,
}

/// Arrivo sul dominio: scambia il token con una sessione di questo dominio e porta alla pagina.
#[utoipa::path(get, path = "/auth/handoff", tag = "auth", params(HandoffRedeem),
    responses((status = 303, description = "Sessione aperta, reindirizzamento alla pagina"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn handoff_redeem(
    _tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    Query(q): Query<HandoffRedeem>,
) -> Result<Response, AppError> {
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
        return Err(AppError::TokenInvalid);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomi_host_ammessi() {
        assert_eq!(
            valid_host("Iscrizioni.Esempio.it.", "piattaforma.it").as_deref(),
            Some("iscrizioni.esempio.it")
        );
        assert_eq!(
            valid_host("esempio.it", "piattaforma.it").as_deref(),
            Some("esempio.it")
        );
        assert!(
            valid_host("ente-a.piattaforma.it", "piattaforma.it").is_none(),
            "sottodominio della piattaforma"
        );
        assert!(valid_host("piattaforma.it", "piattaforma.it").is_none());
        assert!(valid_host("localhost", "piattaforma.it").is_none());
        assert!(valid_host("-x.esempio.it", "piattaforma.it").is_none());
        assert!(valid_host("a_b.esempio.it", "piattaforma.it").is_none());
        assert!(valid_host("iscrizioni.ente-a.localhost", "localhost").is_some());
    }

    #[test]
    fn solo_percorsi_locali_dopo_il_passaggio() {
        assert_eq!(safe_next(Some("/persone?q=a")), "/persone?q=a");
        assert_eq!(safe_next(Some("//evil.example")), "/");
        assert_eq!(safe_next(Some("/\\evil.example")), "/");
        assert_eq!(safe_next(Some("/\t/evil.example")), "/");
        assert_eq!(safe_next(Some("/\n/evil.example")), "/");
        assert_eq!(safe_next(Some("https://evil.example")), "/");
        assert_eq!(safe_next(None), "/");
    }
}
