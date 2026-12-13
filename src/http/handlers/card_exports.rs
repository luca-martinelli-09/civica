//! L'esportazione delle tessere: il file da caricare sul portale dell'ente di affiliazione.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::affiliations::cards_table;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::CardPolicy;
use crate::tabular::FileFormat;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    pub affiliation_body_id: Uuid,
    #[param(nullable)]
    pub season_id: Option<Uuid>,
    /// `csv` (predefinito), `xlsx` o `pdf`.
    #[param(inline)]
    #[param(nullable)]
    pub format: Option<FileFormat>,
}

/// File per il portale dell'ente di affiliazione: anagrafica completa e dati della tessera, una
/// riga per tessera. Permesso `person.read`.
#[utoipa::path(get, path = "/cards/export", tag = "persons", params(ExportQuery), security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<ExportQuery>,
) -> Result<Response, AppError> {
    current.authorize(CardPolicy::view_any, ()).await?;
    let table = cards_table(
        &current.tenant.default_locale,
        q.affiliation_body_id,
        q.season_id,
    )
    .await?;
    table
        .download(
            q.format.unwrap_or(FileFormat::Csv),
            state.pdf_service.as_deref(),
            "Tessere",
        )
        .await
}
