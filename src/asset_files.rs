//! Foto e allegati dei beni dell'inventario: più file per bene (fino a 30), PDF e immagini fino a
//! 10 MB riconosciuti dai primi byte, come i documenti della persona. Li carica e li toglie chi
//! gestisce l'inventario; li vede chi vede le persone.

use crate::State;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::document_files::{FileQuery, MAX_BYTES, sniff};
use crate::error::{AppError, ErrorBody};
use crate::permissions::{INVENTORY_MANAGE, PERSON_READ};
use crate::structure::Saved;

const MAX_FILES: i64 = 30;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AssetFile {
    pub id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: i32,
    pub created_at: DateTime<Utc>,
}

/// I file del bene, dai più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/assets/{id}/files", tag = "inventory", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<AssetFile>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(asset): Path<Uuid>,
) -> Result<Json<Vec<AssetFile>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select id, file_name, content_type, size_bytes, created_at from asset_file
         where asset_id = $1 order by created_at desc",
    )
    .bind(asset)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Aggiunge una foto o un allegato al bene (il file nel corpo). Permesso `inventory.manage`.
#[utoipa::path(post, path = "/assets/{id}/files", tag = "inventory", params(("id" = Uuid, Path), FileQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`document.file_invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn upload(
    State(state): State<AppState>,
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
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, INVENTORY_MANAGE).await?;
    let (exists, count): (bool, i64) = sqlx::query_as(
        "select exists (select 1 from asset where id = $1), (select count(*) from asset_file where asset_id = $1)",
    )
    .bind(asset)
    .fetch_one(&mut *tx)
    .await?;
    if !exists {
        return Err(AppError::NotFound);
    }
    if count >= MAX_FILES {
        return Err(invalid("al massimo 30 file per bene"));
    }
    let id: Uuid = sqlx::query_scalar(
        "insert into asset_file (asset_id, file_name, content_type, size_bytes, data, uploaded_by_account_id)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(asset)
    .bind(&name)
    .bind(kind)
    .bind(body.len() as i32)
    .bind(body.to_vec())
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Il file, da vedere nel browser. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-files/{id}", tag = "inventory", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn download(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let (name, kind, data): (String, String, Vec<u8>) =
        sqlx::query_as("select file_name, content_type, data from asset_file where id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    tx.commit().await?;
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
#[utoipa::path(delete, path = "/asset-files/{id}", tag = "inventory", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn remove(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, INVENTORY_MANAGE).await?;
    let done = sqlx::query("delete from asset_file where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Le rotte dei file dei beni, col limite del corpo alzato per loro sole.
pub fn routes() -> crate::routes::Api {
    use crate::routes::routes;
    crate::routes::Api::new()
        .routes(routes!(list, upload))
        .routes(routes!(download, remove))
        .body_limit(MAX_BYTES + (64 << 10))
}
