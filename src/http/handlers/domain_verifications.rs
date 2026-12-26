//! La verifica di proprietà di un dominio dell'ente con un record TXT.

use laravel::db::{self, values};
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject, Params};

use crate::AppState;
use crate::actions::data::domains::Domain;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::domains::own_domain;
use crate::models::{TenantDomain, TenantDomainPolicy};

/// Nome del record TXT di verifica: `_verification.<host>`.
const TXT_PREFIX: &str = "_verification.";
// shortcut: il nome di prima, per i record già pubblicati; si toglie quando nessun dominio in
// verifica ha più un codice `gestionale-verifica=…`
const OLD_TXT_PREFIX: &str = "_verifica.";

/// Controlla il record TXT `_verification.<host>`: se contiene il codice, il dominio si attiva.
/// Il primo dominio attivo diventa il principale.
#[utoipa::path(post, path = "/domains/{host}/verification", tag = "domains", params(("host" = String, Path)),
    security(("session" = [])),
    responses((status = 200, body = Domain),
              (status = 400, body = ErrorBody, description = "`domain.verification_failed`: record TXT assente o diverso"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(host): Params<String>,
) -> laravel::Result<Json<Domain>> {
    current.authorize(TenantDomainPolicy::manage, ()).await?;
    let domain = own_domain(current.tenant.id, &host).await?;
    let mut found = false;
    for prefix in [TXT_PREFIX, OLD_TXT_PREFIX] {
        let records = state
            .dns
            .txt(format!("{prefix}{}", domain.host))
            .await
            .map_err(|e| AppError::Internal(format!("DNS: {e}")))?;
        found = records
            .iter()
            .any(|r| r.trim() == domain.verification_token);
        if found {
            break;
        }
    }
    if found && crate::actions::data::domains::active_elsewhere(&domain.host).await? {
        return Err(AppError::DomainTaken.into());
    }
    // il primo dominio attivo diventa il principale, nella stessa istruzione che lo segna
    let (tenant, host) = (current.tenant.id, domain.host);
    let name = host.clone();
    let verified_at = if found {
        db::raw!("now()")
    } else {
        db::raw!("verified_at")
    };
    TenantDomain::query()
        .filter(TenantDomain::host.eq(host.clone()) & TenantDomain::tenant_id.eq(tenant))
        .update_values(values! {
            last_checked_at: db::raw!("now()"),
            status: if found { "active" } else { "failed" },
            verified_at: verified_at,
            is_primary: db::raw!(
                "{found} and not exists (select 1 from platform.tenant_domain p
                                         where p.tenant_id = {tenant} and p.is_primary and p.host <> {name})"
            ),
        })
        .await?;
    let domain = Domain::from(own_domain(tenant, &host).await?);
    if found {
        Ok(Json(domain))
    } else {
        Err(AppError::DomainVerificationFailed.into())
    }
}
