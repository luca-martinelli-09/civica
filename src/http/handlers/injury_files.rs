//! Gli allegati di un infortunio (referti, moduli di denuncia): PDF e immagini fino a 10 MB, cifrati
//! anche con la chiave dei documenti particolari. Serve sempre `injury.manage`.

use crate::http::Query;
use axum::body::Bytes;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::document_files::safe_name;
use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::asset_files::AssetFile;
use crate::http::handlers::document_files::FileQuery;
use crate::http::handlers::structure::Saved;
use crate::models::{self, InjuryPolicy};
use crate::support::time::to_utc;

/// L'infortunio, se chi accede lo vede.
async fn visible(injury: Uuid) -> Result<(), AppError> {
    if !models::Injury::query()
        .filter(models::Injury::id.eq(injury))
        .exists()
        .await?
    {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// I file dell'infortunio, dai più recenti. Permesso `injury.manage`.
#[utoipa::path(get, path = "/injuries/{injury}/files", tag = "injuries", params(("injury" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<AssetFile>)))]
pub async fn index(
    current: CurrentAccount,
    Params(injury): Params<Uuid>,
) -> laravel::Result<Json<Vec<AssetFile>>> {
    current.authorize(InjuryPolicy::manage, ()).await?;
    visible(injury).await?;
    let rows = media::list(Collection::InjuryFiles, injury)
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

/// Aggiunge un allegato all'infortunio (il file nel corpo). Permesso `injury.manage`.
#[utoipa::path(post, path = "/injuries/{injury}/files", tag = "injuries", params(("injury" = Uuid, Path), FileQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`document.file_invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(injury): Params<Uuid>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> laravel::Result<Created<Saved>> {
    // il file si controlla prima dei permessi, come sempre
    Collection::InjuryFiles.check(&body)?;
    current.authorize(InjuryPolicy::manage, ()).await?;
    visible(injury).await?;
    let file = media::add(
        Collection::InjuryFiles,
        injury,
        &q.name,
        &body,
        true,
        Some(current.id),
    )
    .await?;
    Ok(Created(Saved { id: file.id }))
}

/// Il file di un infortunio visibile (un id di un altro modello non lo è).
async fn find(id: Uuid) -> Result<models::Media, AppError> {
    let m = media::find_by_id(Collection::InjuryFiles, id).await?;
    // `media` non ha la portata sulla persona: la dà l'infortunio
    visible(m.model_id).await?;
    Ok(m)
}

/// Il file, da vedere nel browser. Permesso `injury.manage`.
#[utoipa::path(get, path = "/injury-files/{injury_file}", tag = "injuries", params(("injury_file" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    current.authorize(InjuryPolicy::manage, ()).await?;
    let m = find(id).await?;
    // dati sanitari: chi li apre resta scritto, come per i documenti particolari
    laravel::db::table("audit_log")
        .insert(laravel::db::values! {
            account_id: current.id,
            action: "read",
            entity: "injury",
            entity_id: m.model_id,
            after: serde_json::json!({"injury_file": id}),
        })
        .await?;
    let data = media::read(&m).await?;
    let safe = safe_name(&m.file_name);
    Ok((
        [
            (header::CONTENT_TYPE, m.content_type),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{safe}\""),
            ),
            (header::CACHE_CONTROL, "private, no-store".into()),
        ],
        data,
    )
        .into_response())
}

/// Toglie un file dell'infortunio. Permesso `injury.manage`.
#[utoipa::path(delete, path = "/injury-files/{injury_file}", tag = "injuries", params(("injury_file" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(InjuryPolicy::manage, ()).await?;
    media::delete(find(id).await?).await?;
    Ok(NoContent)
}
