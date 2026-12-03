//! I fornitori di accesso attivi (Google, Microsoft, quello finto di sviluppo).

use laravel::http::Json;
use laravel::prelude::Inject;
use serde::Serialize;

use crate::AppState;
use crate::tenancy::Tenant;

#[derive(Serialize, utoipa::ToSchema)]
pub struct SsoProvider {
    pub id: String,
    pub label: String,
}

/// Fornitori di accesso attivi, per i pulsanti della pagina di accesso.
#[utoipa::path(get, path = "/auth/sso/providers", tag = "auth",
    responses((status = 200, body = Vec<SsoProvider>)))]
pub async fn index(state: Inject<AppState>, _tenant: Tenant) -> Json<Vec<SsoProvider>> {
    Json(
        state
            .sso
            .providers
            .iter()
            .map(|p| SsoProvider {
                id: p.id.into(),
                label: p.label.into(),
            })
            .collect(),
    )
}
