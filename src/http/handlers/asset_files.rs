//! Foto e allegati dei beni dell'inventario: più file per bene (fino a 30), PDF e immagini fino a
//! 10 MB riconosciuti dai primi byte, come i documenti della persona. Li carica e li toglie chi
//! gestisce l'inventario; li vede chi vede le persone.

use crate::http::Query;
use axum::body::Bytes;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::document_files::safe_name;
use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::document_files::FileQuery;
use crate::http::handlers::structure::Saved;
use crate::models::{self, InventoryPolicy};
use crate::support::time::to_utc;

#[derive(Serialize, utoipa::ToSchema)]
pub struct AssetFile {
    pub id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: i32,
    pub created_at: DateTime<Utc>,
}

/// I file del bene, dai più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/assets/{asset}/files", tag = "inventory", params(("asset" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<AssetFile>)))]
pub async fn index(
    current: CurrentAccount,
    asset: crate::models::Asset,
) -> laravel::Result<Json<Vec<AssetFile>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let rows = media::list(Collection::AssetFiles, asset.id)
        .await?
        .into_iter()
        .map(|f| AssetFile {
            id: f.id,
            file_name: f.file_name,
            content_type: f.content_type,
            size_bytes: f.size_bytes.unwrap_or_default(),
            created_at: to_utc(f.created_at),
        })
        .collect();
    Ok(Json(rows))
}

/// Aggiunge una foto o un allegato al bene (il file nel corpo). Permesso `inventory.manage`.
#[utoipa::path(post, path = "/assets/{asset}/files", tag = "inventory", params(("asset" = Uuid, Path), FileQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`document.file_invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(asset): Params<Uuid>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> laravel::Result<Created<Saved>> {
    // il file si controlla prima dei permessi, come sempre
    Collection::AssetFiles.check(&body, None)?;
    current.authorize(InventoryPolicy::manage, ()).await?;
    if !models::Asset::query()
        .filter(models::Asset::id.eq(asset))
        .exists()
        .await?
    {
        return Err(AppError::NotFound.into());
    }
    let file = media::add(
        Collection::AssetFiles,
        asset,
        &q.name,
        &body,
        None,
        false,
        Some(current.id),
    )
    .await?;
    Ok(Created(Saved { id: file.id }))
}

/// Il file del bene `asset_file` (un id di un altro modello non è un file del bene).
async fn find(id: Uuid) -> Result<models::Media, AppError> {
    let m = models::Media::find(id).await?.ok_or(AppError::NotFound)?;
    media::find(Collection::AssetFiles, m.model_id, id).await
}

/// Il file, da vedere nel browser. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-files/{asset_file}", tag = "inventory", params(("asset_file" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let m = find(id).await?;
    let data = media::read(&m).await?;
    let safe = safe_name(&m.file_name);
    Ok((
        [
            (header::CONTENT_TYPE, m.content_type),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{safe}\""),
            ),
            (header::CACHE_CONTROL, "private, max-age=3600".into()),
        ],
        data,
    )
        .into_response())
}

/// Toglie un file del bene. Permesso `inventory.manage`.
#[utoipa::path(delete, path = "/asset-files/{asset_file}", tag = "inventory", params(("asset_file" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::manage, ()).await?;
    media::delete(find(id).await?).await?;
    Ok(NoContent)
}
