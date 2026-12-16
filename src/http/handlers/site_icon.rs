//! L'icona dell'ente del dominio: scheda del browser e app installata.

use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};

use crate::tenancy::Tenant;

/// Icona dell'ente: il PNG caricato, o un SVG con l'iniziale. Pubblica.
#[utoipa::path(get, path = "/site/icon", tag = "domains",
    responses((status = 200, description = "Immagine", content_type = "image/png")))]
pub async fn show(tenant: Tenant) -> laravel::Result<Response> {
    let (kind, bytes) = crate::actions::site_theme::icon(&tenant).await?;
    Ok((
        [
            (CONTENT_TYPE, kind),
            (CACHE_CONTROL, "public, max-age=3600".to_owned()),
        ],
        bytes,
    )
        .into_response())
}
