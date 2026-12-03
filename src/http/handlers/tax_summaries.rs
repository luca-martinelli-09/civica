//! Detrazioni dell'anno di tutti i paganti, anche come file.

use crate::http::Query;
use axum::response::Response;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::fiscal::{
    BY_ENTITY, DeductionSummary, summary, tax_summary_table, year_or_last,
};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::PaymentPolicy;
use crate::tabular::FileFormat;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntitySummaryQuery {
    /// Anno delle ricevute (predefinito: l'anno scorso).
    #[param(nullable)]
    pub year: Option<i16>,
    /// Entità che ha emesso le ricevute; senza, tutte.
    #[param(nullable)]
    pub legal_entity_id: Option<Uuid>,
    /// `csv` (predefinito), `xlsx` o `pdf`; solo per l'esportazione.
    #[param(inline, nullable)]
    pub format: Option<FileFormat>,
}

async fn entity_summary(
    _state: &AppState,
    current: &CurrentAccount,
    q: &EntitySummaryQuery,
) -> Result<Vec<DeductionSummary>, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = summary(
        BY_ENTITY,
        q.legal_entity_id,
        year_or_last(q.year),
        &current.tenant.default_locale,
    )
    .await?;
    Ok(rows)
}

/// Detrazioni dell'anno di tutti i paganti: per chi prepara i 730 o la comunicazione all'Agenzia.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal/tax-summary", tag = "money", params(EntitySummaryQuery),
    security(("session" = [])), responses((status = 200, body = Vec<DeductionSummary>)))]
pub async fn index(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<EntitySummaryQuery>,
) -> laravel::Result<Json<Vec<DeductionSummary>>> {
    Ok(Json(entity_summary(&state, &current, &q).await?))
}

/// Le stesse detrazioni come file, una riga per pagante, beneficiario e detrazione. Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal/tax-summary/export", tag = "money", params(EntitySummaryQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn export(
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
