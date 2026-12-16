//! L'icona dell'app dell'ente. Si vede in `site_icon`.

use axum::body::Bytes;
use laravel::http::NoContent;

use crate::actions::site_theme::{remove_icon, set_icon};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::STRUCTURE_MANAGE;

/// Carica l'icona dell'app (PNG di 512 × 512 pixel, al massimo 512 KB): il corpo è il file.
/// Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/theme/icon", tag = "structure",
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`branding.logo_invalid`"), (status = 403, body = ErrorBody)))]
pub async fn update(current: CurrentAccount, body: Bytes) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    set_icon(current.tenant.id, &body).await?;
    Ok(NoContent)
}

/// Toglie l'icona: torna l'iniziale dell'ente. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/tenant/theme/icon", tag = "structure", security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 403, body = ErrorBody)))]
pub async fn destroy(current: CurrentAccount) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    remove_icon(current.tenant.id).await?;
    Ok(NoContent)
}
