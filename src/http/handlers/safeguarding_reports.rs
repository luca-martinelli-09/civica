//! Le segnalazioni riservate, che legge solo il responsabile in carica dell'entità (nemmeno
//! l'amministratore); ogni lettura va nell'audit.

use laravel::http::Json;
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::actions::data::safeguarding_reports::Report;
use crate::actions::safeguarding::REPORT_CONTEXT;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::models::SafeguardingReport;

#[derive(Serialize, utoipa::ToSchema)]
pub struct ReportDetail {
    #[serde(flatten)]
    pub report: Report,
    pub body: String,
}

/// Elenco senza testo. Solo il responsabile in carica; agli altri un elenco vuoto.
#[utoipa::path(get, path = "/safeguarding-reports", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<Report>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Report>>> {
    let rows = crate::actions::data::safeguarding_reports::list(current.person_id).await?;
    Ok(Json(rows))
}

/// Legge una segnalazione: la lettura va nell'audit. Solo il responsabile in carica.
#[utoipa::path(get, path = "/safeguarding-reports/{safeguarding_report}", tag = "safeguarding", params(("safeguarding_report" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = ReportDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<ReportDetail>> {
    let report = crate::actions::data::safeguarding_reports::find(current.person_id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let enc = SafeguardingReport::query()
        .filter(SafeguardingReport::id.eq(id))
        .value(SafeguardingReport::body_enc)
        .await?
        .ok_or(AppError::NotFound)?;
    let body = String::from_utf8(
        crypto::decrypt(&state.master_key, current.tenant.id, REPORT_CONTEXT, &enc).await?,
    )
    .map_err(|e| AppError::Internal(e.to_string()))?;
    crate::actions::data::safeguarding_reports::audit_read(current.id, id).await?;
    Ok(Json(ReportDetail { report, body }))
}
