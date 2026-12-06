//! Le esportazioni preparate in background, e il loro file quando è pronto.

use axum::response::Response;
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::exports::{done_file, file};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{ExportPolicy, ExportRun as Run};

/// Prepara il file in background: compare fra le esportazioni quando è pronto.
/// Permesso `export.manage`.
#[utoipa::path(post, path = "/export-templates/{export_template}/runs", tag = "exports", params(("export_template" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = Saved), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(ExportPolicy::manage, ()).await?;
    // un modello che non c'è lo rifiuta la chiave esterna
    let run = create!(Run {
        export_template_id: id,
        trigger: "manual",
        created_by_account_id: current.id,
    })
    .await
    .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    crate::jobs::BuildExport {
        tenant: current.tenant.id,
        run_id: run,
    }
    .dispatch()
    .await?;
    Ok(Created(Saved { id: run }))
}

/// Il file di un'esportazione pronta. Permesso `export.manage`.
#[utoipa::path(get, path = "/export-runs/{export_run}/file", tag = "exports", params(("export_run" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn download(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    current.authorize(ExportPolicy::manage, ()).await?;
    let (name, kind, data) = done_file(current.tenant.id, Run::id.eq(id)).await?;
    Ok(file(name, kind, data))
}
