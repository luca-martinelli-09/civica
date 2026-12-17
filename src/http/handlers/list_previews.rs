//! L'anteprima di un elenco con i filtri, la ricerca, l'ordine e le colonne scelte, e la richiesta
//! OData che ne viene.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;

use crate::actions::lists::{List, ListParams, Request, info, request, text};
use crate::actions::odata;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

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
    /// La richiesta OData con le scelte fatte: si apre nel costruttore o si salva.
    pub q: String,
}

/// L'elenco col suo permesso, e la richiesta con le scelte fatte.
pub(crate) async fn prepare(
    current: &CurrentAccount,
    code: &str,
    p: &ListParams,
) -> Result<(&'static List, Request), AppError> {
    // un elenco che non è nel catalogo è una rotta che non c'è
    let list = info(code).map_err(|_| AppError::NotFound)?;
    current.require(list.permission).await?;
    Ok((list, request(list, current.id, p).await?))
}

/// Anteprima di un elenco con i filtri, la ricerca, l'ordine e le colonne scelte. Permesso
/// dell'elenco (es. `ledger.manage` per la prima nota).
#[utoipa::path(get, path = "/lists/{code}/preview", tag = "exports",
    params(("code" = String, Path), ListParams, crate::pagination::PageQuery), security(("session" = [])),
    responses((status = 200, body = ListPreview),
              (status = 400, body = ErrorBody, description = "`export.invalid`, `query.field_unknown` (con `detail`)")))]
pub async fn show(
    current: CurrentAccount,
    Params(code): Params<String>,
    Query(p): Query<ListParams>,
    Query(page): Query<crate::pagination::PageQuery>,
) -> laravel::Result<Json<ListPreview>> {
    let (_, request) = prepare(&current, &code, &p).await?;
    let out = odata::run(
        &request.q,
        current.id,
        page.per_page(),
        page.offset() as u32,
    )
    .await?;
    Ok(Json(ListPreview {
        all_headers: request.headers,
        total: out.total,
        per_page: page.per_page(),
        rows: out
            .table
            .rows
            .iter()
            .map(|r| r.iter().map(text).collect())
            .collect(),
        headers: out.table.headers,
        q: request.q,
    }))
}
