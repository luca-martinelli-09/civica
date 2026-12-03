//! Il controllo del proxy prima di emettere un certificato per un dominio.

use crate::http::Query;
use laravel::db::{self, col};
use laravel::prelude::{Inject, StatusCode};

use crate::AppState;
use crate::models::TenantDomain;
use crate::tenancy::{host_name, slug_from_host};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TlsAsk {
    pub domain: String,
}

/// Per il proxy (es. Caddy `on_demand_tls ask`): 200 solo per domini attivi o sottodomini di enti
/// esistenti, così nessuno fa emettere certificati per nomi a caso.
#[utoipa::path(get, path = "/tls-ask", tag = "domains", params(TlsAsk),
    responses((status = 200, description = "Certificato ammesso"), (status = 404, description = "Dominio sconosciuto")))]
pub async fn show(state: Inject<AppState>, Query(q): Query<TlsAsk>) -> laravel::Result<StatusCode> {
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
