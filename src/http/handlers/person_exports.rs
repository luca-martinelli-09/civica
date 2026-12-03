//! Elenco delle persone in CSV, Excel o PDF, con le colonne scelte e la ricerca dell'elenco.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject};
use serde_json::json;

use crate::AppState;
use crate::actions::person_io::{COLUMNS, export_logged, people_table};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::i18n;
use crate::models::PersonPolicy;
use crate::tabular::FileFormat;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    #[param(inline)]
    pub format: FileFormat,
    /// Colonne separate da virgola, fra quelle di `COLUMNS` e `custom.<chiave>` per i campi
    /// personalizzati leggibili (mai i dati particolari); vuoto = tutte quelle di `COLUMNS`.
    pub columns: Option<String>,
    /// Stessa ricerca e ordine dell'elenco.
    pub q: Option<String>,
    pub sort: Option<String>,
}

/// Elenco delle persone in CSV o Excel, con la ricerca dell'elenco. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/export", tag = "persons", params(ExportQuery), security(("session" = [])),
    responses((status = 200, description = "File da scaricare", content_type = "application/octet-stream"),
              (status = 400, body = ErrorBody, description = "`export.column_unknown`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(query): Query<ExportQuery>,
) -> laravel::Result<Response> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let locale = current.tenant.default_locale.clone();
    let table = people_table(
        Some(&current),
        &locale,
        query.columns.as_deref(),
        query.q.as_deref(),
        query.sort.as_deref(),
    )
    .await?;
    // gli stessi codici di colonna di people_table, che li ha già controllati
    let names: Vec<String> = match query.columns.as_deref().map(str::trim) {
        None | Some("") => COLUMNS.iter().map(|c| (*c).to_owned()).collect(),
        Some(list) => list.split(',').map(|c| c.trim().to_owned()).collect(),
    };
    export_logged(
        current.id,
        json!({"columns": names, "rows": table.rows.len(), "q": query.q, "format": query.format}),
    )
    .await?;
    table
        .download(
            query.format,
            state.pdf_service.as_deref(),
            &i18n::t(&locale, "export-persons-title", &[]),
        )
        .await
        .map_err(Into::into)
}
