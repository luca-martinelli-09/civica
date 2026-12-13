//! Gli incassi per sezione di un periodo come file.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject};

use crate::AppState;
use crate::actions::section_revenue::revenue_table;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::http::handlers::section_revenue::RevenueQuery;
use crate::models::PaymentPolicy;
use crate::support::time::to_naive;
use crate::tabular::FileFormat;

/// Gli stessi incassi per sezione come file. Permesso `payment.record`.
#[utoipa::path(get, path = "/revenue/by-section/export", tag = "money", params(RevenueQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<RevenueQuery>,
) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let table = revenue_table(
        &current.tenant.default_locale,
        q.legal_entity_id,
        to_naive(q.from),
        to_naive(q.to),
    )
    .await?;
    table
        .download(
            q.format.unwrap_or(FileFormat::Csv),
            state.pdf_service.as_deref(),
            &format!("Incassi per sezione dal {} al {}", q.from, q.to),
        )
        .await
}
