//! Il file di un modello di esportazione, generato al momento.

use axum::response::Response;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::data::export_templates as data;
use crate::actions::exports::{build, file};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::ExportPolicy;

/// Il file del modello, generato ora. Permesso `export.manage`.
#[utoipa::path(get, path = "/export-templates/{export_template}/file", tag = "exports", params(("export_template" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    current.authorize(ExportPolicy::manage, ()).await?;
    let (name, kind, data, _) = build(id, current.id).await?;
    data::audit_export(current.id, id).await?;
    Ok(file(name, kind, data))
}
