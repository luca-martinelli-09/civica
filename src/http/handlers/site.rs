//! L'ente del dominio della richiesta, per le pagine pubbliche e la pagina d'arrivo.

use laravel::http::Json;
use laravel::prelude::Inject;
use serde::Serialize;

use crate::AppState;
use crate::error::ErrorBody;
use crate::tenancy::Tenant;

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
    /// Colori e icona delle pagine.
    pub theme: crate::actions::site_theme::SiteTheme,
}

/// Ente del dominio della richiesta. Pubblico.
#[utoipa::path(get, path = "/site", tag = "domains",
    responses((status = 200, body = Site), (status = 404, body = ErrorBody, description = "`tenant.not_found`")))]
pub async fn show(state: Inject<AppState>, tenant: Tenant) -> laravel::Result<Json<Site>> {
    Ok(Json(Site {
        theme: crate::actions::site_theme::current(tenant.id).await?,
        backoffice_host: format!("{}.{}", tenant.slug, state.base_domain),
        name: tenant.name,
        backoffice: tenant.backoffice,
        family_signup: tenant.family_signup,
    }))
}
