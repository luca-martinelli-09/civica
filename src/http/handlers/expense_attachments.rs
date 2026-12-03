//! Giustificativi delle spese.

use crate::http::Query;
use axum::body::Bytes;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::model::row;

use crate::actions::ledger::invalid;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, LedgerPolicy};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AttachmentQuery {
    pub name: String,
}

/// Allega il giustificativo di una spesa (il file nel corpo, il tipo nell'intestazione).
/// Permesso `ledger.manage`.
#[utoipa::path(put, path = "/expenses/{expense}/attachment", tag = "ledger", params(("expense" = Uuid, Path), AttachmentQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Query(q): Query<AttachmentQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> laravel::Result<NoContent> {
    if body.is_empty() {
        return Err(invalid("file vuoto").into());
    }
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_owned();
    current.authorize(LedgerPolicy::manage, ()).await?;
    let path = crate::files::put(current.tenant.id, "spese", &body).await?;
    let replaced = models::ExpenseAttachment::find(id).await?.map(|a| a.path);
    models::ExpenseAttachment::upsert(
        [row!(models::ExpenseAttachment {
            expense_id: id,
            file_name: q.name.trim(),
            content_type: kind,
            path,
        })],
        (
            models::ExpenseAttachment::tenant_id,
            models::ExpenseAttachment::expense_id,
        ),
        (
            models::ExpenseAttachment::file_name,
            models::ExpenseAttachment::content_type,
            models::ExpenseAttachment::path,
        ),
    )
    .await?;
    if let Some(replaced) = replaced {
        crate::files::forget(replaced).await?;
    }
    Ok(NoContent)
}

/// Il giustificativo di una spesa. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/expenses/{expense}/attachment", tag = "ledger", params(("expense" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> Result<Response, AppError> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let file = models::ExpenseAttachment::find(id)
        .await?
        .ok_or(AppError::NotFound)?;
    let data = crate::files::get(current.tenant.id, "spese", &file.path).await?;
    let name = file.file_name.replace(['"', '\\', '\r', '\n'], "_");
    Ok((
        [
            (header::CONTENT_TYPE, file.content_type),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        data,
    )
        .into_response())
}
