//! L'esportazione di un ente archiviato: la console la prepara e la scarica prima di eliminarlo.

use axum::response::Response;
use laravel::http::NoContent;
use laravel::prelude::{Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::console::record;
use crate::actions::data::platform_tenant_archives as data;
use crate::auth::Operator;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_tenant_archives::internal;
use crate::http::handlers::platform_tenants::find;

const CONTEXT: &str = "platform.tenant.export";

/// Prepara l'esportazione di un ente archiviato: tutte le sue righe e i suoi file in un archivio,
/// da scaricare prima di eliminarlo. Ne sostituisce una precedente.
#[utoipa::path(post, path = "/platform/tenants/{tenant}/export", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.not_archived`")))]
pub async fn store(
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
pub async fn show(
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
