//! Il PDF unico dei documenti di più record, quando è pronto.

use axum::response::Response;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// Il PDF di una stampa pronta, per chi l'ha chiesta.
#[utoipa::path(get, path = "/document-bundles/{document_bundle}/file", tag = "documents",
    params(("document_bundle" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    let bytes = crate::actions::document_bundles::file(&current, id).await?;
    let name = format!("documenti-{}.pdf", crate::tenancy::today().await?);
    Ok(crate::actions::document_templates::file(
        bytes,
        "application/pdf",
        Some(format!("inline; filename=\"{name}\"")),
    )?)
}
