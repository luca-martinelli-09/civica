//! Le esportazioni preparate in background, e il loro file quando è pronto.

use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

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
    let authorization_hash = crate::actions::exports::authorization(id, current.id).await?;
    let run = create!(Run {
        export_template_id: id,
        trigger: "manual",
        authorization_hash,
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
