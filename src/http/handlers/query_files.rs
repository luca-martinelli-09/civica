//! Il file di una richiesta OData; l'esportazione resta nel registro delle attività.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::Inject;
use serde_json::json;

use crate::AppState;
use crate::actions::odata::{self, MAX_ROWS};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::list_files::FileQuery;
use crate::http::handlers::query_previews::QueryText;
use crate::tabular::FileFormat;

/// La richiesta come file. Permessi degli insiemi toccati; resta nel registro delle attività.
#[utoipa::path(get, path = "/queries/file", tag = "exports", params(QueryText, FileQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream"),
              (status = 400, body = ErrorBody, description = "`export.invalid` (con `detail`)")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(p): Query<QueryText>,
    Query(f): Query<FileQuery>,
) -> laravel::Result<Response> {
    let out = odata::run(&p.q, current.id, MAX_ROWS).await?;
    crate::actions::data::queries::log_export(
        current.id,
        json!({"query": p.q, "rows": out.table.rows.len()}),
    )
    .await?;
    Ok(out
        .table
        .download(
            f.format.unwrap_or(FileFormat::Xlsx),
            state.pdf_service.as_deref(),
            "Esportazione",
        )
        .await?)
}
