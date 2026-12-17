//! L'anteprima di una richiesta OData: le prime righe e la richiesta letta, per il costruttore.

use crate::http::Query;
use laravel::http::Json;
use serde::Serialize;

use crate::actions::lists::text;
use crate::actions::odata;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct QueryText {
    /// La richiesta OData, es. `persons?$select=lastName,firstName&$filter=age lt 18`.
    pub q: String,
    /// Righe dell'anteprima (predefinito 50, al massimo 1000).
    pub rows: Option<u32>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryPreview {
    /// La richiesta letta, per il costruttore.
    pub query: odata::Query,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Quante righe ha il file.
    pub total: usize,
}

/// Esegue una richiesta e ne mostra le prime righe. Permessi degli insiemi toccati.
#[utoipa::path(get, path = "/queries/preview", tag = "exports", params(QueryText),
    security(("session" = [])),
    responses((status = 200, body = QueryPreview),
              (status = 400, body = ErrorBody, description = "`export.invalid`, `query.field_unknown` (con `detail`)")))]
pub async fn show(
    current: CurrentAccount,
    Query(p): Query<QueryText>,
) -> laravel::Result<Json<QueryPreview>> {
    let limit = p.rows.unwrap_or(50).clamp(1, 1000);
    let out = odata::run(&p.q, current.id, limit, 0).await?;
    Ok(Json(QueryPreview {
        query: out.query,
        total: out.total,
        rows: out
            .table
            .rows
            .iter()
            .map(|r| r.iter().map(text).collect())
            .collect(),
        headers: out.table.headers,
    }))
}
