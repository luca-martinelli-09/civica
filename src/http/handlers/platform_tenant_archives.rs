//! Archiviazione ed eliminazione definitiva di un ente dalla console. Archiviato, l'ente non si
//! apre più dal suo dominio e i lavori pianificati lo saltano; si ripristina entro 30 giorni. Si
//! elimina solo da archiviato, scrivendo il suo indirizzo, e dopo aver scaricato la sua
//! esportazione (il backup di `backup::dump`, cifrato con la chiave della piattaforma sul disco).
//! Nessuna eliminazione automatica: la decide sempre un operatore.

use crate::http::Valid;
use axum::response::Response;
use laravel::http::NoContent;
use laravel::prelude::{Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::console::{purge, record};
use crate::actions::data::platform_tenant_archives as data;
use crate::auth::Operator;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_tenants::find;

const CONTEXT: &str = "platform.tenant.export";

fn internal(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(e.to_string())
}

/// Toglie dal disco l'esportazione, se c'è.
async fn forget_export(path: Option<String>) -> Result<(), AppError> {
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
pub async fn archive(operator: Operator, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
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

/// Ripristina un ente archiviato da meno di 30 giorni: torna attivo. L'esportazione fatta da
/// archiviato si toglie (un'altra archiviazione ne vorrà una nuova).
#[utoipa::path(post, path = "/platform/tenants/{tenant}/restore", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.not_archived`, `console.archive_expired`")))]
pub async fn restore(operator: Operator, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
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

/// Prepara l'esportazione di un ente archiviato: tutte le sue righe e i suoi file in un archivio,
/// da scaricare prima di eliminarlo. Ne sostituisce una precedente.
#[utoipa::path(post, path = "/platform/tenants/{tenant}/export", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.not_archived`")))]
pub async fn export(
    state: Inject<AppState>,
    operator: Operator,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let tenant = find(id).await?;
    if tenant.status != "archived" {
        return Err(AppError::ConsoleNotArchived.into());
    }
    // shortcut: l'archivio si fa nella richiesta, in memoria; per enti di molti GB diventa un job
    let (bytes, counts) = crate::backup::dump(id).await.map_err(internal)?;
    let sealed = crypto::encrypt_platform(&state.master_key, CONTEXT, id, &bytes);
    let path = format!("piattaforma/esportazioni/{id}.zip.enc");
    laravel::storage::put(&path, sealed).await?;
    data::set_export(id, &path).await?;
    record(
        &operator,
        "tenant.export",
        Some(("tenant", id)),
        json!({ "bytes": bytes.len(), "rows": counts.values().sum::<usize>() }),
    )
    .await?;
    Ok(NoContent)
}

/// Scarica l'esportazione dell'ente archiviato (un archivio ZIP che `tenant-restore` sa
/// ripristinare); scaricata, l'ente si può eliminare.
#[utoipa::path(get, path = "/platform/tenants/{tenant}/export", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 200, body = Vec<u8>, content_type = "application/zip"),
              (status = 404, body = ErrorBody, description = "`not_found`: nessuna esportazione")))]
pub async fn download(
    state: Inject<AppState>,
    operator: Operator,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    let tenant = find(id).await?;
    let path = data::export_path(id).await?.ok_or(AppError::NotFound)?;
    let sealed = laravel::storage::get(&path).await?;
    let bytes = crypto::decrypt_platform(&state.master_key, CONTEXT, id, &sealed)?;
    data::mark_downloaded(id).await?;
    record(
        &operator,
        "tenant.export_download",
        Some(("tenant", id)),
        json!({}),
    )
    .await?;
    let name = format!("{}-{}.zip", tenant.slug, crate::tenancy::today_offline());
    Ok(crate::actions::exports::file(
        name,
        "application/zip".into(),
        bytes,
    ))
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
