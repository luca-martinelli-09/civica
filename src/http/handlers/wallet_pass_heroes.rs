//! L'immagine grande della tessera in Google Wallet, in fondo al pass.

use axum::body::Bytes;
use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;

use crate::actions::google_wallet;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{LegalEntity, MembershipPolicy};

/// Carica l'immagine grande (PNG o JPEG, al massimo 512 KB; Google consiglia 1032×812): il corpo è
/// il file. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/wallet-pass/hero", tag = "members",
    params(("legal_entity" = Uuid, Path)),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`image.invalid`"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    entity: LegalEntity,
    body: Bytes,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    // Google legge solo PNG e JPEG
    if !body.starts_with(b"\x89PNG\r\n\x1a\n") && !body.starts_with(&[0xff, 0xd8, 0xff]) {
        return Err(AppError::ImageInvalid.into());
    }
    let sha = crate::actions::branding::store_image(&body)
        .await
        .map_err(|_| AppError::ImageInvalid)?;
    google_wallet::save_hero(entity.id, Some(sha)).await?;
    Ok(NoContent)
}

/// Toglie l'immagine grande. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/legal-entities/{legal_entity}/wallet-pass/hero", tag = "members",
    params(("legal_entity" = Uuid, Path)), security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn destroy(current: CurrentAccount, entity: LegalEntity) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    google_wallet::save_hero(entity.id, None).await?;
    Ok(NoContent)
}
