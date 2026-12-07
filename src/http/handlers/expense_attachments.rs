//! Giustificativi delle spese.

use crate::http::Query;
use axum::body::Bytes;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Expense, LedgerPolicy};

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
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Query(q): Query<AttachmentQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> laravel::Result<NoContent> {
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    Collection::ExpenseAttachment.check(&body, kind.as_deref())?;
    current.authorize(LedgerPolicy::manage, ()).await?;
    if !Expense::query().filter(Expense::id.eq(id)).exists().await? {
        return Err(AppError::NotFound.into());
    }
    media::add(
        Collection::ExpenseAttachment,
        id,
        &q.name,
        &body,
        kind.as_deref(),
        false,
        Some(current.id),
    )
    .await?;
    Ok(NoContent)
}

/// Il giustificativo di una spesa. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/expenses/{expense}/attachment", tag = "ledger", params(("expense" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> Result<Response, AppError> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let m = media::first(Collection::ExpenseAttachment, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let data = media::read(&m).await?;
    let name = m.file_name.replace(['"', '\\', '\r', '\n'], "_");
    Ok((
        [
            (header::CONTENT_TYPE, m.content_type),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        data,
    )
        .into_response())
}
