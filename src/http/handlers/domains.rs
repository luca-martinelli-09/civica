//! Domini propri dell'ente (analisi §13.13): aggiunta, verifica di proprietà con un record TXT,
//! controllo per i certificati del proxy, e passaggio fra domini dello stesso ente senza rifare
//! l'accesso (token di passaggio monouso, decisione D1).

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token};
use crate::error::{AppError, ErrorBody};
use crate::models::{TenantDomain, TenantDomainPolicy};
use crate::sql::Fetch as _;
use crate::support::time::to_utc;
use crate::tenancy::slug_from_host;

/// Nome del record TXT di verifica: `_verifica.<host>`.
pub const TXT_PREFIX: &str = "_verifica.";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Domain {
    pub host: String,
    /// `pending`, `active`, `failed`, `disabled`.
    pub status: String,
    /// Valore da pubblicare nel record TXT `_verifica.<host>`.
    pub verification_token: String,
    pub is_primary: bool,
    pub allow_backoffice: bool,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub verified_at: Option<chrono::DateTime<chrono::Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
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
pub async fn index(
    state: Inject<AppState>,
    current: CurrentAccount,
) -> laravel::Result<Json<DomainList>> {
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(req): Valid<NewDomain>,
) -> laravel::Result<Created<Domain>> {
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
    Ok(Created(domain))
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
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(host): Params<String>,
) -> laravel::Result<Json<Domain>> {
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
        Err(AppError::DomainVerificationFailed.into())
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
    Params(host): Params<String>,
    Valid(req): Valid<DomainUpdate>,
) -> laravel::Result<Json<Domain>> {
    current.authorize(TenantDomainPolicy::manage, ()).await?;
    let mut domain = own_domain(current.tenant.id, &host).await?;
    update!(domain {
        allow_backoffice: req.allow_backoffice,
    })
    .await?;
    Ok(Json(Domain::from(domain)))
}

/// Toglie il dominio: torna libero, ma un altro ente dovrà verificarlo di nuovo.
#[utoipa::path(delete, path = "/domains/{host}", tag = "domains", params(("host" = String, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(host): Params<String>,
) -> laravel::Result<NoContent> {
    current.authorize(TenantDomainPolicy::manage, ()).await?;
    let removed = TenantDomain::query()
        .filter(TenantDomain::host.eq(host.to_ascii_lowercase()))
        .filter(TenantDomain::tenant_id.eq(current.tenant.id))
        .delete()
        .await?;
    if removed == 0 {
        Err(AppError::NotFound.into())
    } else {
        Ok(NoContent)
    }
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
}
