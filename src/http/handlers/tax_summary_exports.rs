//! L'esportazione delle detrazioni dell'anno di tutti i paganti, come file.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject};

use crate::AppState;
use crate::actions::fiscal::{tax_summary_table, year_or_last};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::http::handlers::tax_summaries::EntitySummaryQuery;
use crate::models::PaymentPolicy;
use crate::tabular::FileFormat;

/// Le stesse detrazioni come file, una riga per pagante, beneficiario e detrazione. Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal/tax-summary/export", tag = "money", params(EntitySummaryQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<EntitySummaryQuery>,
) -> Result<Response, AppError> {
    let year = year_or_last(q.year);
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let table = tax_summary_table(
        &current.tenant.default_locale,
        year.into(),
        q.legal_entity_id,
    )
    .await?;
    table
        .download(
            q.format.unwrap_or(FileFormat::Csv),
            state.pdf_service.as_deref(),
            &format!("Detrazioni {year}"),
        )
        .await
}
