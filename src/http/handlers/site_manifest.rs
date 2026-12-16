//! Il manifest dell'ente del dominio: con questo il sito si installa come app, col nome, l'icona e
//! il colore dell'ente.

use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::actions::site_theme::{ICON_SIDE, current};
use crate::tenancy::Tenant;

/// Manifest dell'app (Web App Manifest). Pubblico.
#[utoipa::path(get, path = "/site/manifest", tag = "domains",
    responses((status = 200, description = "Manifest", content_type = "application/manifest+json")))]
pub async fn show(tenant: Tenant) -> laravel::Result<Response> {
    let theme = current(tenant.id).await?;
    let icon = match &theme.icon {
        Some(sha) => json!({
            "src": format!("/api/site/icon?v={sha}"), "type": "image/png",
            "sizes": format!("{ICON_SIDE}x{ICON_SIDE}"), "purpose": "any maskable"
        }),
        None => json!({
            "src": format!("/api/site/icon?v={}", &theme.accent[1..]), "type": "image/svg+xml",
            "sizes": "any", "purpose": "any maskable"
        }),
    };
    let manifest = json!({
        "id": "/",
        "name": tenant.name,
        "lang": tenant.default_locale,
        // la radice porta ognuno al posto suo; dove il gestionale non si apre, si va al portale
        "start_url": if tenant.backoffice { "/" } else { "/portale" },
        "scope": "/",
        "display": "standalone",
        "theme_color": theme.accent,
        "background_color": "#ffffff",
        "icons": [icon],
    });
    Ok((
        [(CONTENT_TYPE, "application/manifest+json")],
        manifest.to_string(),
    )
        .into_response())
}
