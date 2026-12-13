//! L'anteprima di un elenco con i filtri, la ricerca, l'ordine e le colonne scelte.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::{Inject, Params};
use serde::Serialize;

use crate::AppState;
use crate::actions::lists::{ListParams, build, info, shape, text};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::tabular::Table;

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

pub(crate) async fn prepare(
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
pub async fn show(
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
