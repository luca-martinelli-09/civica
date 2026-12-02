//! Le firme del presidente e del segretario di un'entità giuridica, per i modelli dei documenti.

use axum::body::Bytes;
use laravel::http::NoContent;
use laravel::model::{Column, row, update};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::branding::store_image;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::branding::{entity_exists, upsert};
use crate::models::Branding as Saved;
use crate::models::LegalEntityPolicy;

/// La colonna della firma di una carica: solo presidente e segretario.
fn signature_column(role: &str) -> Result<Column<Saved, Option<String>>, AppError> {
    match role {
        "president" => Ok(Saved::president_signature_sha256),
        "secretary" => Ok(Saved::secretary_signature_sha256),
        _ => Err(AppError::NotFound),
    }
}

/// Carica la firma del presidente o del segretario dell'entità (un'immagine come il logo, meglio un
/// PNG trasparente): nei modelli è `{{ president_signature }}` o `{{ secretary_signature }}`.
/// Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/branding/signatures/{role}", tag = "structure",
    params(("legal_entity" = Uuid, Path), ("role" = String, Path, description = "`president` o `secretary`")),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`branding.logo_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params((id, role)): Params<(Uuid, String)>,
    body: Bytes,
) -> laravel::Result<NoContent> {
    let column = signature_column(&role)?;
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    entity_exists(id).await?;
    let sha = store_image(&body).await?;
    let of = |r: &str| (role == r).then(|| sha.clone());
    upsert(
        row!(Saved {
            legal_entity_id: id,
            president_signature_sha256: of("president"),
            secretary_signature_sha256: of("secretary"),
        }),
        [column],
    )
    .await?;
    Ok(NoContent)
}

/// Toglie una firma; i documenti già emessi la conservano. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/legal-entities/{legal_entity}/branding/signatures/{role}", tag = "structure",
    params(("legal_entity" = Uuid, Path), ("role" = String, Path)), security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params((id, role)): Params<(Uuid, String)>,
) -> laravel::Result<NoContent> {
    signature_column(&role)?;
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let signature = Saved::query().filter(Saved::legal_entity_id.eq(id));
    if role == "president" {
        update!(signature {
            president_signature_sha256: None::<String>
        })
        .await?;
    } else {
        update!(signature {
            secretary_signature_sha256: None::<String>
        })
        .await?;
    }
    Ok(NoContent)
}
