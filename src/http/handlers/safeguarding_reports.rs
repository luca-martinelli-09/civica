//! Le segnalazioni riservate, che legge solo il responsabile in carica dell'entità (nemmeno
//! l'amministratore); ogni lettura va nell'audit.

use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use laravel::http::{Json, NoContent};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use laravel::db::{self, values};
use laravel::model::update;

use crate::AppState;
use crate::actions::safeguarding::REPORT_CONTEXT;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::models::{SafeguardingOfficer as Appointed, SafeguardingReport};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Report {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub legal_entity_name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub submitted_at: DateTime<Utc>,
    /// Null se anonima.
    pub reporter_name: Option<String>,
    /// `received`, `in_progress`, `closed`.
    pub status: String,
    pub handled_by_name: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ReportDetail {
    #[serde(flatten)]
    pub report: Report,
    pub body: String,
}

/// Le segnalazioni che legge chi accede: quelle delle entità di cui è il responsabile in carica.
// SQL (con `MINE`): il filtro del responsabile in carica in `join`, i nomi, il contratto in chrono
const MINE: &str = "select r.id, r.legal_entity_id, e.name as legal_entity_name, r.submitted_at,
        rp.first_name || ' ' || rp.last_name as reporter_name, r.status,
        hp.first_name || ' ' || hp.last_name as handled_by_name
     from safeguarding_report r
     join legal_entity e on e.tenant_id = r.tenant_id and e.id = r.legal_entity_id
     join safeguarding_officer o on o.tenant_id = r.tenant_id and o.legal_entity_id = r.legal_entity_id
          and o.valid_to is null and o.person_id = $1
     left join person rp on rp.tenant_id = r.tenant_id and rp.id = r.reporter_person_id
     left join person hp on hp.tenant_id = r.tenant_id and hp.id = r.handled_by_person_id";

/// Elenco senza testo. Solo il responsabile in carica; agli altri un elenco vuoto.
#[utoipa::path(get, path = "/safeguarding-reports", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<Report>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Report>>> {
    // SQL: `MINE`, vedi sopra
    let rows = crate::sql::query_built(&format!(
        "{MINE} order by r.status = 'closed', r.submitted_at desc"
    ))
    .bind(current.person_id)
    .all()
    .await?;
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
    // SQL: `MINE`, vedi sopra
    let report: Report = crate::sql::query_built(&format!("{MINE} where r.id = $2"))
        .bind(current.person_id)
        .bind(id)
        .optional()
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
    db::table("audit_log")
        .insert(values! {
            account_id: current.id,
            action: "read",
            entity: "safeguarding_report",
            entity_id: id,
        })
        .await?;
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
    db::table("audit_log")
        .insert(values! {
            account_id: current.id,
            action: "update",
            entity: "safeguarding_report",
            entity_id: id,
            after: json!({"status": s.status}),
        })
        .await?;
    Ok(NoContent)
}
