//! Le segnalazioni riservate, che legge solo il responsabile in carica dell'entità (nemmeno
//! l'amministratore); ogni lettura va nell'audit.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::model::update;

use crate::AppState;
use crate::actions::data::safeguarding_reports::Report;
use crate::actions::safeguarding::REPORT_CONTEXT;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::models::{SafeguardingOfficer as Appointed, SafeguardingReport};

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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ReportStatus {
    /// `in_progress` o `closed`.
    pub status: String,
}

/// Prende in carico o chiude una segnalazione. Solo il responsabile in carica.
#[utoipa::path(post, path = "/safeguarding-reports/{safeguarding_report}/status", tag = "safeguarding", params(("safeguarding_report" = Uuid, Path)),
    request_body = ReportStatus, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update_status(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(s): Valid<ReportStatus>,
) -> laravel::Result<NoContent> {
    if !["in_progress", "closed"].contains(&s.status.as_str()) {
        return Err(AppError::SafeguardingInvalid("stato".into()).into());
    }
    // solo nelle entità di cui chi accede è il responsabile in carica, nella stessa istruzione
    let mine = Appointed::query()
        .filter(Appointed::valid_to.is_null() & Appointed::person_id.eq(current.person_id))
        .select_column(Appointed::legal_entity_id);
    let done = update!(SafeguardingReport::query().filter(
        SafeguardingReport::id.eq(id) & SafeguardingReport::legal_entity_id.is_in(mine)
    ) {
        status: &s.status,
        handled_by_person_id: current.person_id,
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    crate::actions::data::safeguarding_reports::audit_status(current.id, id, &s.status).await?;
    Ok(NoContent)
}
