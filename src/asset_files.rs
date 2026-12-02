//! Foto e allegati dei beni dell'inventario: più file per bene (fino a 30), PDF e immagini fino a
//! 10 MB riconosciuti dai primi byte, come i documenti della persona. Li carica e li toglie chi
//! gestisce l'inventario; li vede chi vede le persone.

use crate::sql::Fetch as _;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::model::create;

use crate::actions::document_files::{MAX_BYTES, sniff};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::document_files::FileQuery;
use crate::http::handlers::structure::Saved;
use crate::models::{self, InventoryPolicy};
use crate::support::time::to_utc;

const MAX_FILES: u64 = 30;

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
pub async fn list(
    current: CurrentAccount,
    Path(asset): Path<Uuid>,
) -> Result<Json<Vec<AssetFile>>, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let rows = models::AssetFile::query()
        .filter(models::AssetFile::asset_id.eq(asset))
        .order_by(models::AssetFile::created_at.desc())
        .get()
        .await?
        .into_iter()
        .map(|f| AssetFile {
            id: f.id,
            file_name: f.file_name,
            content_type: f.content_type,
            size_bytes: f.size_bytes,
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
pub async fn upload(
    current: CurrentAccount,
    Path(asset): Path<Uuid>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let invalid = |why: &str| AppError::FileInvalid(why.into());
    if body.is_empty() || body.len() > MAX_BYTES {
        return Err(invalid("file vuoto o oltre 10 MB"));
    }
    let kind = sniff(&body).ok_or_else(|| invalid("solo PDF, JPEG, PNG, WebP o HEIC"))?;
    let name: String = q.name.trim().chars().take(200).collect();
    if name.is_empty() {
        return Err(invalid("nome del file"));
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    if !models::Asset::query()
        .filter(models::Asset::id.eq(asset))
        .exists()
        .await?
    {
        return Err(AppError::NotFound);
    }
    let count = models::AssetFile::query()
        .filter(models::AssetFile::asset_id.eq(asset))
        .count()
        .await?;
    if count >= MAX_FILES {
        return Err(invalid("al massimo 30 file per bene"));
    }
    let path = crate::files::put(current.tenant.id, "beni", &body).await?;
    let file = create!(models::AssetFile {
        asset_id: asset,
        file_name: &name,
        content_type: kind,
        size_bytes: body.len() as i32,
        path,
        uploaded_by_account_id: current.id,
    })
    .await?;
    Ok((StatusCode::CREATED, Json(Saved { id: file.id })))
}

/// Il file, da vedere nel browser. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-files/{asset_file}", tag = "inventory", params(("asset_file" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn download(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<Response, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let models::AssetFile {
        file_name: name,
        content_type: kind,
        path,
        ..
    } = models::AssetFile::find(id)
        .await?
        .ok_or(AppError::NotFound)?;
    let data = crate::files::get(current.tenant.id, "beni", &path).await?;
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .-_()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok((
        [
            (header::CONTENT_TYPE, kind),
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
pub async fn remove(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.authorize(InventoryPolicy::manage, ()).await?;
    // SQL: `delete … returning path`: il file esce dal disco una volta sola
    let path: String = crate::sql::query("delete from asset_file where id = $1 returning path")
        .bind(id)
        .scalar_optional()
        .await?
        .ok_or(AppError::NotFound)?;
    crate::files::forget(path).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Le rotte dei file dei beni, col limite del corpo alzato per loro sole.
pub fn routes() -> crate::routes::Api {
    use crate::routes::routes;
    crate::routes::Api::new()
        .routes(routes!(self::list, self::upload))
        .routes(routes!(self::download, self::remove))
        .body_limit(MAX_BYTES + (64 << 10))
}
