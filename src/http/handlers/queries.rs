//! Esportazioni con una richiesta OData: il catalogo degli insiemi e dei campi, l'anteprima e il
//! file. Solo GET, così le usa anche un assistente col token MCP in sola lettura.

use crate::http::Query;
use axum::response::Response;
use laravel::http::Json;
use laravel::prelude::Inject;
use serde::Serialize;
use serde_json::json;

use crate::AppState;
use crate::actions::lists::text;
use crate::actions::odata::catalog::{ENTITIES, Kind};
use crate::actions::odata::{self, MAX_ROWS};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::lists::FileQuery;
use crate::permissions::has;
use crate::tabular::FileFormat;

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryField {
    pub name: String,
    pub label: String,
    pub kind: Kind,
    /// I codici ammessi, se il campo ha un elenco chiuso.
    pub values: Vec<QueryCode>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryCode {
    pub value: String,
    pub label: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryNav {
    pub name: String,
    pub label: String,
    /// Insieme collegato.
    pub target: String,
    /// Più righe: si usa con `any`/`all`, `$count`, `aggregate`.
    pub many: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryEntity {
    pub name: String,
    pub label: String,
    /// Si può usare come insieme di partenza.
    pub root: bool,
    pub fields: Vec<QueryField>,
    pub navs: Vec<QueryNav>,
}

/// Gli insiemi che l'account può esportare, con campi e collegamenti (solo verso insiemi permessi).
#[utoipa::path(get, path = "/queries/catalog", tag = "exports", security(("session" = [])),
    responses((status = 200, body = Vec<QueryEntity>)))]
pub async fn catalog(current: CurrentAccount) -> laravel::Result<Json<Vec<QueryEntity>>> {
    let mut allowed = vec![];
    for e in ENTITIES {
        if current.tenant.backoffice && has(current.id, e.permission).await? {
            allowed.push(e.name);
        }
    }
    Ok(Json(
        ENTITIES
            .iter()
            .filter(|e| allowed.contains(&e.name))
            .map(|e| QueryEntity {
                name: e.name.into(),
                label: e.label.into(),
                root: e.root,
                fields: e
                    .fields
                    .iter()
                    .map(|f| QueryField {
                        name: f.name.into(),
                        label: f.label.into(),
                        kind: f.kind,
                        values: f
                            .values
                            .iter()
                            .map(|(value, label)| QueryCode {
                                value: (*value).into(),
                                label: (*label).into(),
                            })
                            .collect(),
                    })
                    .collect(),
                navs: e
                    .navs
                    .iter()
                    .filter(|n| allowed.contains(&n.target))
                    .map(|n| QueryNav {
                        name: n.name.into(),
                        label: n.label.into(),
                        target: n.target.into(),
                        many: n.many,
                    })
                    .collect(),
            })
            .collect(),
    ))
}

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
              (status = 400, body = ErrorBody, description = "`export.invalid` (con `detail`)")))]
pub async fn preview(
    current: CurrentAccount,
    Query(p): Query<QueryText>,
) -> laravel::Result<Json<QueryPreview>> {
    let limit = p.rows.unwrap_or(50).clamp(1, 1000);
    let out = odata::run(&p.q, current.id, limit).await?;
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

/// La richiesta come file. Permessi degli insiemi toccati; resta nel registro delle attività.
#[utoipa::path(get, path = "/queries/file", tag = "exports", params(QueryText, FileQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream"),
              (status = 400, body = ErrorBody, description = "`export.invalid` (con `detail`)")))]
pub async fn export(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(p): Query<QueryText>,
    Query(f): Query<FileQuery>,
) -> laravel::Result<Response> {
    let out = odata::run(&p.q, current.id, MAX_ROWS).await?;
    laravel::db::table("audit_log")
        .insert(laravel::db::values! {
            account_id: current.id,
            action: "export",
            entity: "query",
            after: json!({"query": p.q, "rows": out.table.rows.len()}),
        })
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
