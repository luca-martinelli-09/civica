//! Il file di un elenco, in `xlsx`, `csv` o `pdf`; l'esportazione resta nel registro delle attività.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::{Inject, Params};
use serde_json::json;

use crate::AppState;
use crate::actions::lists::{ListParams, info};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::list_previews::prepare;
use crate::tabular::FileFormat;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FileQuery {
    /// `xlsx` (predefinito), `csv` o `pdf`.
    #[param(nullable, value_type = Option<String>)]
    pub format: Option<FileFormat>,
}

/// L'elenco come file. Permesso dell'elenco; l'esportazione resta nel registro delle attività.
#[utoipa::path(get, path = "/lists/{code}/file", tag = "exports",
    params(("code" = String, Path), ListParams, FileQuery), security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream"),
              (status = 400, body = ErrorBody, description = "`export.invalid` (con `detail`)")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(code): Params<String>,
    Query(p): Query<ListParams>,
    Query(f): Query<FileQuery>,
) -> laravel::Result<Response> {
    let (table, _) = prepare(&state, &current, &code, &p).await?;
    crate::actions::data::lists::audit_export(
        current.id,
        json!({"list": code, "rows": table.rows.len(), "filters": p}),
    )
    .await?;
    let label = info(&code)?.label;
    Ok(table
        .download(
            f.format.unwrap_or(FileFormat::Xlsx),
            state.pdf_service.as_deref(),
            label,
        )
        .await?)
}
