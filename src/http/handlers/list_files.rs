//! Il file di un elenco, in `xlsx`, `csv` o `pdf`; l'esportazione resta nel registro delle attività.

use crate::http::Query;
use crate::support::time::to_naive;
use axum::response::Response;
use laravel::prelude::{Inject, Params};
use serde_json::json;

use crate::AppState;
use crate::actions::lists::ListParams;
use crate::actions::odata;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::list_previews::prepare;
use crate::tabular::{FileFormat, Table};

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
              (status = 400, body = ErrorBody, description = "`export.invalid`, `query.field_unknown` (con `detail`)")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(code): Params<String>,
    Query(p): Query<ListParams>,
    Query(f): Query<FileQuery>,
) -> laravel::Result<Response> {
    let (list, request) = prepare(&current, &code, &p).await?;
    let table = Table {
        name: format!("{}-{}", list.file, crate::tenancy::today_offline()),
        archival: list.archival,
        ..odata::run_all(&request.q, current.id).await?.table
    };
    crate::actions::data::lists::audit_export(
        current.id,
        json!({"list": code, "rows": table.rows.len(), "filters": p}),
    )
    .await?;
    // il titolo del PDF dice anche il periodo, se l'elenco ne ha uno
    let label = list.label;
    let title = match (p.from.map(to_naive), p.to.map(to_naive)) {
        (Some(from), Some(to)) => format!(
            "{label} dal {} al {}",
            from.format("%d/%m/%Y"),
            to.format("%d/%m/%Y")
        ),
        _ => label.to_owned(),
    };
    Ok(table
        .download(
            f.format.unwrap_or(FileFormat::Xlsx),
            state.pdf_service.as_deref(),
            &title,
        )
        .await?)
}
