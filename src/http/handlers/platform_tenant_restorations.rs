//! Il ripristino di un ente archiviato da meno di 30 giorni: torna attivo.

use laravel::http::NoContent;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::actions::console::record;
use crate::actions::data::platform_tenant_archives as data;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_tenant_archives::forget_export;
use crate::http::handlers::platform_tenants::find;

/// Ripristina un ente archiviato da meno di 30 giorni: torna attivo. L'esportazione fatta da
/// archiviato si toglie (un'altra archiviazione ne vorrà una nuova).
#[utoipa::path(post, path = "/platform/tenants/{tenant}/restoration", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.not_archived`, `console.archive_expired`")))]
pub async fn store(operator: Operator, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    let tenant = find(id).await?;
    if tenant.status != "archived" {
        return Err(AppError::ConsoleNotArchived.into());
    }
    if tenant.archive_expired {
        return Err(AppError::ConsoleArchiveExpired.into());
    }
    let path = data::export_path(id).await?;
    data::restore(id).await?;
    forget_export(path).await?;
    record(&operator, "tenant.restore", Some(("tenant", id)), json!({})).await?;
    Ok(NoContent)
}
