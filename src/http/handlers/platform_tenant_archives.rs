//! Archiviazione ed eliminazione definitiva di un ente dalla console. Archiviato, l'ente non si
//! apre più dal suo dominio e i lavori pianificati lo saltano; si ripristina entro 30 giorni. Si
//! elimina solo da archiviato, scrivendo il suo indirizzo, e dopo aver scaricato la sua
//! esportazione (il backup di `backup::dump`, cifrato con la chiave della piattaforma sul disco).
//! Nessuna eliminazione automatica: la decide sempre un operatore.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::actions::console::{purge, record};
use crate::actions::data::platform_tenant_archives as data;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_tenants::find;

pub(crate) fn internal(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(e.to_string())
}

/// Toglie dal disco l'esportazione, se c'è.
pub(crate) async fn forget_export(path: Option<String>) -> Result<(), AppError> {
    if let Some(path) = path {
        match laravel::storage::delete(&path).await {
            Ok(()) => {}
            Err(e) if e.is::<laravel::storage::NotFound>() => {}
            Err(e) => return Err(internal(e)),
        }
    }
    Ok(())
}

/// Archivia l'ente: non si apre più, i dati restano per 30 giorni.
#[utoipa::path(post, path = "/platform/tenants/{tenant}/archive", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.archived`")))]
pub async fn store(operator: Operator, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    let tenant = find(id).await?;
    let done = data::archive(id).await?;
    if done == 0 {
        return Err(AppError::ConsoleArchived.into());
    }
    record(
        &operator,
        "tenant.archive",
        Some(("tenant", id)),
        json!({ "before": tenant.status }),
    )
    .await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TenantDeletion {
    /// L'indirizzo dell'ente, scritto per conferma.
    pub slug: String,
}

/// Elimina per sempre un ente archiviato, con la sua esportazione già scaricata: tutte le righe,
/// i file e l'esportazione stessa. Nel registro restano nome, indirizzo e righe tolte.
#[utoipa::path(delete, path = "/platform/tenants/{tenant}", tag = "platform", params(("tenant" = Uuid, Path)),
    request_body = TenantDeletion,
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`console.slug_mismatch`"),
              (status = 409, body = ErrorBody, description = "`console.not_archived`, `console.export_required`")))]
pub async fn destroy(
    operator: Operator,
    Params(id): Params<Uuid>,
    Valid(d): Valid<TenantDeletion>,
) -> laravel::Result<NoContent> {
    let tenant = find(id).await?;
    if tenant.status != "archived" {
        return Err(AppError::ConsoleNotArchived.into());
    }
    if d.slug.trim() != tenant.slug {
        return Err(AppError::ConsoleSlugMismatch.into());
    }
    let (path, downloaded) = data::export_state(id).await?;
    if path.is_none() || downloaded.is_none() {
        return Err(AppError::ConsoleExportRequired.into());
    }
    let rows = purge(id).await.map_err(internal)?;
    forget_export(path).await?;
    record(
        &operator,
        "tenant.delete",
        Some(("tenant", id)),
        json!({ "slug": tenant.slug, "name": tenant.name, "rows": rows }),
    )
    .await?;
    tracing::warn!(operator = %operator.id, tenant = %id, slug = tenant.slug, rows, "ente eliminato");
    Ok(NoContent)
}
