//! Il file di un'esportazione preparata in background, quando è pronto.

use axum::response::Response;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::exports::{done_file, file};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{ExportPolicy, ExportRun as Run};

/// Il file di un'esportazione pronta. Permesso `export.manage`.
#[utoipa::path(get, path = "/export-runs/{export_run}/file", tag = "exports", params(("export_run" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    current.authorize(ExportPolicy::manage, ()).await?;
    let (name, kind, data) = done_file(
        current.tenant.id,
        Run::id.eq(id) & Run::created_by_account_id.eq(current.id),
    )
    .await?;
    Ok(file(name, kind, data))
}
