//! Il logo di un'entità giuridica, salvato per impronta: un documento emesso ritrova sempre quello
//! con cui è nato.

use axum::body::Bytes;
use laravel::http::NoContent;
use laravel::model::{row, update};
use laravel::prelude::Authorizable as _;

use crate::actions::branding::store_image;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::branding::upsert;
use crate::models::Branding as Saved;
use crate::models::{LegalEntity, LegalEntityPolicy};

/// Carica il logo dell'entità (PNG, JPEG, WebP o SVG, al massimo 512 KB): il corpo è il file.
/// Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/branding/logo", tag = "structure", params(("legal_entity" = Uuid, Path)),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`branding.logo_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    entity: LegalEntity,
    body: Bytes,
) -> laravel::Result<NoContent> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let id = entity.id;
    let sha = store_image(&body).await?;
    upsert(
        row!(Saved {
            legal_entity_id: id,
            logo_sha256: sha,
        }),
        [Saved::logo_sha256],
    )
    .await?;
    Ok(NoContent)
}

/// Toglie il logo dall'entità; i documenti già emessi lo conservano. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/legal-entities/{legal_entity}/branding/logo", tag = "structure", params(("legal_entity" = Uuid, Path)),
    security(("session" = [])), responses((status = 204, description = "Tolto")))]
pub async fn destroy(
    current: CurrentAccount,
    entity: crate::models::LegalEntity,
) -> laravel::Result<NoContent> {
    let id = entity.id;
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    update!(Saved::query().filter(Saved::legal_entity_id.eq(id)) {
        logo_sha256: None::<String>,
    })
    .await?;
    Ok(NoContent)
}
