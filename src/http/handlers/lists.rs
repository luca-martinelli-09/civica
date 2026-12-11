//! Esportazioni in un posto solo: il catalogo degli elenchi da scaricare, l'anteprima con i
//! filtri, la ricerca, l'ordine e le colonne scelte, e il file. Il catalogo e la costruzione degli
//! elenchi sono in `actions::lists`.

use crate::http::Query;
use axum::response::Response;
use laravel::http::Json;
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use serde_json::json;

use crate::AppState;
use crate::actions::lists::{LISTS, ListParams, build, info, shape, text};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::has;
use crate::tabular::{FileFormat, Table};

#[derive(Serialize, utoipa::ToSchema)]
pub struct ListInfo {
    pub code: String,
    /// Nome in italiano; l'interfaccia lo traduce dal codice.
    pub label: String,
    pub filters: Vec<String>,
    pub required: Vec<String>,
}

/// Gli elenchi che l'account può esportare.
#[utoipa::path(get, path = "/lists", tag = "exports", security(("session" = [])),
    responses((status = 200, body = Vec<ListInfo>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ListInfo>>> {
    let mut out = vec![];
    for l in LISTS {
        if current.tenant.backoffice && has(current.id, l.permission).await? {
            out.push(ListInfo {
                code: l.code.into(),
                label: l.label.into(),
                filters: l.filters.iter().map(|f| (*f).into()).collect(),
                required: l.required.iter().map(|f| (*f).into()).collect(),
            });
        }
    }
    Ok(Json(out))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ListPreview {
    /// Tutte le intestazioni dell'elenco, per scegliere colonne e ordine.
    pub all_headers: Vec<String>,
    /// Le intestazioni scelte.
    pub headers: Vec<String>,
    /// Le righe della pagina, già cercate, ordinate e con le colonne scelte.
    pub rows: Vec<Vec<String>>,
    /// Righe per pagina.
    pub per_page: u32,
    /// Quante righe ha il file.
    pub total: usize,
}

async fn prepare(
    _state: &AppState,
    current: &CurrentAccount,
    code: &str,
    p: &ListParams,
) -> Result<(Table, Vec<String>), AppError> {
    // un elenco che non è nel catalogo è una rotta che non c'è
    let list = info(code).map_err(|_| AppError::NotFound)?;
    current.require(list.permission).await?;
    let locale = current.tenant.default_locale.clone();
    let table = build(Some(current), &locale, code, p).await?;
    let all = table.headers.clone();
    Ok((shape(table, p), all))
}

/// Anteprima di un elenco con i filtri, la ricerca, l'ordine e le colonne scelte. Permesso
/// dell'elenco (es. `ledger.manage` per la prima nota).
#[utoipa::path(get, path = "/lists/{code}/preview", tag = "exports",
    params(("code" = String, Path), ListParams, crate::pagination::PageQuery), security(("session" = [])),
    responses((status = 200, body = ListPreview),
              (status = 400, body = ErrorBody, description = "`export.invalid` (con `detail`)")))]
pub async fn preview(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(code): Params<String>,
    Query(p): Query<ListParams>,
    Query(page): Query<crate::pagination::PageQuery>,
) -> laravel::Result<Json<ListPreview>> {
    let (table, all_headers) = prepare(&state, &current, &code, &p).await?;
    Ok(Json(ListPreview {
        all_headers,
        total: table.rows.len(),
        per_page: page.per_page(),
        rows: table
            .rows
            .iter()
            .skip(page.offset() as usize)
            .take(page.per_page() as usize)
            .map(|r| r.iter().map(text).collect())
            .collect(),
        headers: table.headers,
    }))
}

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
pub async fn export(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(code): Params<String>,
    Query(p): Query<ListParams>,
    Query(f): Query<FileQuery>,
) -> laravel::Result<Response> {
    let (table, _) = prepare(&state, &current, &code, &p).await?;
    laravel::db::table("audit_log")
        .insert(laravel::db::values! {
            account_id: current.id,
            action: "export",
            entity: "list",
            after: json!({"list": code, "rows": table.rows.len(), "filters": p}),
        })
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
