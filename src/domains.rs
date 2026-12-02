//! Domini propri dell'ente (analisi §13.13): aggiunta, verifica di proprietà con un record TXT,
//! controllo per i certificati del proxy, e passaggio fra domini dello stesso ente senza rifare
//! l'accesso (token di passaggio monouso, decisione D1).

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token, session_cookie, start_session, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::permissions::DOMAIN_MANAGE;
use crate::tenancy::{Tenant, begin, host_name, slug_from_host};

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

/// Domini propri dell'ente. Permesso `domain.manage`.
#[utoipa::path(get, path = "/domains", tag = "domains", security(("session" = [])),
    responses((status = 200, body = DomainList), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<DomainList>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    let items = sqlx::query_as::<_, Domain>(&format!(
        "select {COLUMNS} from platform.tenant_domain where tenant_id = $1 order by is_primary desc, host"
    ))
    .bind(current.tenant.id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(DomainList {
        items,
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
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    let domain = sqlx::query_as::<_, Domain>(&format!(
        "insert into platform.tenant_domain (host, tenant_id, verification_token) values ($1, $2, $3)
         on conflict (host) do update
            set tenant_id = excluded.tenant_id, verification_token = excluded.verification_token,
                status = 'pending', verified_at = null, last_checked_at = null, is_primary = false
            where platform.tenant_domain.status <> 'active' or platform.tenant_domain.tenant_id = excluded.tenant_id
         returning {COLUMNS}"
    ))
    .bind(&host)
    .bind(current.tenant.id)
    .bind(format!("gestionale-verifica={}", &new_token()[..32]))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::DomainTaken)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(domain)))
}

async fn own_domain(
    tx: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    host: &str,
) -> Result<Domain, AppError> {
    sqlx::query_as::<_, Domain>(&format!(
        "select {COLUMNS} from platform.tenant_domain where host = $1 and tenant_id = $2"
    ))
    .bind(host.to_ascii_lowercase())
    .bind(tenant_id)
    .fetch_optional(tx)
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
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    let domain = own_domain(&mut tx, current.tenant.id, &host).await?;
    let records = state
        .dns
        .txt(format!("{TXT_PREFIX}{}", domain.host))
        .await
        .map_err(|e| AppError::Internal(format!("DNS: {e}")))?;
    let found = records
        .iter()
        .any(|r| r.trim() == domain.verification_token);
    let domain = sqlx::query_as::<_, Domain>(&format!(
        "update platform.tenant_domain set last_checked_at = now(),
                status = case when $3 then 'active' else 'failed' end,
                verified_at = case when $3 then now() else verified_at end,
                is_primary = $3 and not exists (select 1 from platform.tenant_domain p
                                                where p.tenant_id = $2 and p.is_primary and p.host <> $1)
         where host = $1 and tenant_id = $2 returning {COLUMNS}"
    ))
    .bind(&domain.host)
    .bind(current.tenant.id)
    .bind(found)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(host): Path<String>,
    Json(req): Json<DomainUpdate>,
) -> Result<Json<Domain>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    let domain = sqlx::query_as::<_, Domain>(&format!(
        "update platform.tenant_domain set allow_backoffice = $3 where host = $1 and tenant_id = $2
         returning {COLUMNS}"
    ))
    .bind(host.to_ascii_lowercase())
    .bind(current.tenant.id)
    .bind(req.allow_backoffice)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(Json(domain))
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(host): Path<String>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    let removed =
        sqlx::query("delete from platform.tenant_domain where host = $1 and tenant_id = $2")
            .bind(host.to_ascii_lowercase())
            .bind(current.tenant.id)
            .execute(&mut *tx)
            .await?;
    tx.commit().await?;
    if removed.rows_affected() == 0 {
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
    let known: bool = sqlx::query_scalar(
        "select exists (select 1 from platform.tenant_domain where host = $1 and status = 'active')
             or exists (select 1 from platform.tenant where slug = $2)",
    )
    .bind(&host)
    .bind(slug_from_host(&host, &state.base_domain))
    .fetch_one(&state.pool)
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
    let mut tx = current.begin(&state.pool).await?;
    let same_tenant = slug_from_host(&host, &state.base_domain).as_deref() == Some(current.tenant.slug.as_str())
        || sqlx::query_scalar::<_, bool>(
            "select exists (select 1 from platform.tenant_domain where host = $1 and tenant_id = $2 and status = 'active')",
        )
        .bind(&host)
        .bind(current.tenant.id)
        .fetch_one(&mut *tx)
        .await?;
    if !same_tenant {
        return Err(AppError::NotFound);
    }
    let token = new_token();
    sqlx::query(
        "insert into auth_token (account_id, purpose, token_hash, expires_at)
         values ($1, 'handoff', $2, now() + make_interval(secs => $3))",
    )
    .bind(current.id)
    .bind(token_hash(&token))
    .bind(f64::from(HANDOFF_SECONDS))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
    tenant: Tenant,
    jar: CookieJar,
    Query(q): Query<HandoffRedeem>,
) -> Result<Response, AppError> {
    let mut tx = begin(&state.pool, tenant.id).await?;
    let account_id: Uuid = sqlx::query_scalar(
        "update auth_token set used_at = now()
         where token_hash = $1 and purpose = 'handoff' and used_at is null and expires_at > now()
         returning account_id",
    )
    .bind(token_hash(&q.token))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::TokenInvalid)?;
    let session = start_session(&mut tx, account_id).await?;
    tx.commit().await?;
    let mut response = (
        jar.add(session_cookie(&state, session)),
        Redirect::to(&safe_next(q.next.as_deref())),
    )
        .into_response();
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
