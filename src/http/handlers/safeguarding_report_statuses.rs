//! Lo stato di una segnalazione riservata: il responsabile in carica la prende in carico o la chiude.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use laravel::model::update;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{SafeguardingOfficer as Appointed, SafeguardingReport};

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
pub async fn store(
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
