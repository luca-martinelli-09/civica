//! Safeguarding (analisi M11, D.Lgs. 39/2021 art. 16): il responsabile della protezione di ogni
//! entità, il codice di condotta a versioni con l'accettazione di staff e tesserati (e l'elenco
//! di chi manca), le segnalazioni riservate. Una segnalazione la legge solo il responsabile in
//! carica, nemmeno l'amministratore: il testo è cifrato con la chiave dell'ente, ogni lettura va
//! nell'audit, e quella anonima non conserva né la persona né l'account di chi scrive.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::permissions::SAFEGUARDING_MANAGE;

const REPORT_CONTEXT: &str = "safeguarding_report.body";

fn invalid(why: impl Into<String>) -> AppError {
    AppError::SafeguardingInvalid(why.into())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Officer {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub valid_from: NaiveDate,
    pub contact_email: Option<String>,
    pub public: bool,
}

#[derive(Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ConductCode {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub version: i32,
    pub title: String,
    pub body: String,
    pub published_on: NaiveDate,
    pub renew_months: Option<i32>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct EntitySafeguarding {
    pub legal_entity_id: Uuid,
    pub legal_entity_name: String,
    pub officer: Option<Officer>,
    pub code: Option<ConductCode>,
}

const OFFICER: &str =
    "select o.id, o.person_id, p.first_name || ' ' || p.last_name as person_name, o.valid_from,
        coalesce(o.contact_email, p.email) as contact_email, o.public
     from safeguarding_officer o join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
     where o.legal_entity_id = $1 and o.valid_to is null";

const LATEST_CODE: &str =
    "select id, legal_entity_id, version, title, body, published_on, renew_months
     from conduct_code where legal_entity_id = $1 order by version desc limit 1";

pub(crate) async fn latest_code(
    conn: &mut PgConnection,
    entity: Uuid,
) -> Result<Option<ConductCode>, sqlx::Error> {
    sqlx::query_as(LATEST_CODE)
        .bind(entity)
        .fetch_optional(conn)
        .await
}

/// Responsabile e codice in vigore di ogni entità. Permesso `safeguarding.manage`.
#[utoipa::path(get, path = "/safeguarding", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<EntitySafeguarding>)))]
pub async fn overview(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<EntitySafeguarding>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, SAFEGUARDING_MANAGE).await?;
    let entities: Vec<(Uuid, String)> =
        sqlx::query_as("select id, name from legal_entity order by name")
            .fetch_all(&mut *tx)
            .await?;
    let mut out = Vec::with_capacity(entities.len());
    for (id, name) in entities {
        out.push(EntitySafeguarding {
            legal_entity_id: id,
            legal_entity_name: name,
            officer: sqlx::query_as(OFFICER)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?,
            code: latest_code(&mut tx, id).await?,
        });
    }
    tx.commit().await?;
    Ok(Json(out))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OfficerInput {
    pub person_id: Uuid,
    /// Recapito per le segnalazioni; se manca, l'email della persona.
    pub contact_email: Option<String>,
    pub public: bool,
}

/// Nomina il responsabile della protezione dell'entità: chi c'era finisce oggi.
/// Permesso `safeguarding.manage`.
#[utoipa::path(put, path = "/legal-entities/{id}/safeguarding-officer", tag = "safeguarding",
    params(("id" = Uuid, Path)), request_body = OfficerInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn set_officer(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(entity): Path<Uuid>,
    Json(o): Json<OfficerInput>,
) -> Result<StatusCode, AppError> {
    let email = o
        .contact_email
        .map(|e| e.trim().to_owned())
        .filter(|e| !e.is_empty());
    if email.as_ref().is_some_and(|e| !e.contains('@')) {
        return Err(invalid("recapito"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, SAFEGUARDING_MANAGE).await?;
    let same: Option<Uuid> = sqlx::query_scalar(
        "select id from safeguarding_officer where legal_entity_id = $1 and valid_to is null and person_id = $2",
    )
    .bind(entity)
    .bind(o.person_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(id) = same {
        sqlx::query(
            "update safeguarding_officer set contact_email = $2, public = $3 where id = $1",
        )
        .bind(id)
        .bind(&email)
        .bind(o.public)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "update safeguarding_officer set valid_to = current_date where legal_entity_id = $1 and valid_to is null",
        )
        .bind(entity)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into safeguarding_officer (legal_entity_id, person_id, contact_email, public) values ($1, $2, $3, $4)",
        )
        .bind(entity)
        .bind(o.person_id)
        .bind(&email)
        .bind(o.public)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ConductCodeInput {
    pub title: String,
    pub body: String,
    pub renew_months: Option<i32>,
}

/// Pubblica una nuova versione del codice di condotta: da quel momento va riaccettata.
/// Permesso `safeguarding.manage`.
#[utoipa::path(post, path = "/legal-entities/{id}/conduct-codes", tag = "safeguarding",
    params(("id" = Uuid, Path)), request_body = ConductCodeInput, security(("session" = [])),
    responses((status = 201, body = ConductCode), (status = 400, body = ErrorBody)))]
pub async fn publish_code(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(entity): Path<Uuid>,
    Json(c): Json<ConductCodeInput>,
) -> Result<(StatusCode, Json<ConductCode>), AppError> {
    if c.title.trim().is_empty() || c.body.trim().is_empty() {
        return Err(invalid("titolo e testo"));
    }
    if c.renew_months.is_some_and(|m| m <= 0) {
        return Err(invalid("rinnovo"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, SAFEGUARDING_MANAGE).await?;
    let code = sqlx::query_as(
        "insert into conduct_code (legal_entity_id, version, title, body, renew_months)
         values ($1, coalesce((select max(version) from conduct_code where legal_entity_id = $1), 0) + 1, $2, $3, $4)
         returning id, legal_entity_id, version, title, body, published_on, renew_months",
    )
    .bind(entity)
    .bind(c.title.trim())
    .bind(c.body.trim())
    .bind(c.renew_months)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(code)))
}

/// Chi deve accettare il codice dell'entità: lo staff con un incarico in corso in una sua
/// sezione e i tesserati in corso. `$1` è l'entità.
pub(crate) const REQUIRED: &str = "select x.person_id, array_agg(distinct x.reason order by x.reason) as reasons
     from (select g.person_id, 'staff' as reason from engagement g
           join section u on u.tenant_id = g.tenant_id and u.id = g.section_id
           where u.legal_entity_id = $1 and g.valid_from <= current_date
             and (g.valid_to is null or g.valid_to >= current_date)
           union all
           select m.person_id, 'member' from membership m where m.legal_entity_id = $1 and m.ended_on is null) x
     group by x.person_id";

/// Accettazione valida della versione in vigore: `$2` è il codice, la persona viene dalla query.
pub(crate) const ACCEPTED: &str = "exists (select 1 from conduct_acceptance a join conduct_code c on c.tenant_id = a.tenant_id and c.id = a.conduct_code_id
        where a.conduct_code_id = $2 and a.person_id = r.person_id
          and (c.renew_months is null or a.accepted_at >= now() - make_interval(months => c.renew_months)))";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PendingConduct {
    pub person_id: Uuid,
    pub person_name: String,
    /// `member` e/o `staff`.
    pub reasons: Vec<String>,
    /// L'ultima accettazione, di una versione precedente o scaduta.
    pub last_accepted_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct PendingQuery {
    pub legal_entity_id: Uuid,
}

/// Chi non ha accettato la versione in vigore del codice. Permesso `safeguarding.manage`.
#[utoipa::path(get, path = "/conduct-pending", tag = "safeguarding", params(PendingQuery),
    security(("session" = [])), responses((status = 200, body = Vec<PendingConduct>)))]
pub async fn pending(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<PendingQuery>,
) -> Result<Json<Vec<PendingConduct>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, SAFEGUARDING_MANAGE).await?;
    let Some(code) = latest_code(&mut tx, q.legal_entity_id).await? else {
        return Ok(Json(vec![]));
    };
    let rows = sqlx::query_as(&format!(
        "select r.person_id, p.first_name || ' ' || p.last_name as person_name, r.reasons,
                (select max(a.accepted_at) from conduct_acceptance a join conduct_code c on c.tenant_id = a.tenant_id and c.id = a.conduct_code_id
                 where a.person_id = r.person_id and c.legal_entity_id = $1) as last_accepted_at
         from ({REQUIRED}) r join person p on p.tenant_id = app_tenant() and p.id = r.person_id
         where p.deleted_at is null and not {ACCEPTED}
         order by p.last_name, p.first_name"
    ))
    .bind(q.legal_entity_id)
    .bind(code.id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AcceptanceInput {
    pub conduct_code_id: Uuid,
}

/// Registra l'accettazione firmata su carta. Permesso `safeguarding.manage`.
#[utoipa::path(post, path = "/persons/{id}/conduct-acceptance", tag = "safeguarding",
    params(("id" = Uuid, Path)), request_body = AcceptanceInput, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn record_acceptance(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(a): Json<AcceptanceInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, SAFEGUARDING_MANAGE).await?;
    accept(&mut tx, a.conduct_code_id, person, "paper", current.id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn accept(
    conn: &mut PgConnection,
    code: Uuid,
    person: Uuid,
    channel: &str,
    account: Uuid,
) -> Result<(), AppError> {
    let done = sqlx::query(
        "insert into conduct_acceptance (conduct_code_id, person_id, channel, recorded_by_account_id)
         select $1, $2, $3, $4 where exists (select 1 from conduct_code where id = $1)",
    )
    .bind(code)
    .bind(person)
    .bind(channel)
    .bind(account)
    .execute(conn)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalConduct {
    pub person_id: Uuid,
    pub person_name: String,
    pub code: ConductCode,
}

/// I codici da accettare per chi accede e i minori di cui è tutore. Basta l'accesso.
#[utoipa::path(get, path = "/portal/conduct", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<PortalConduct>)))]
pub async fn portal_conduct(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<PortalConduct>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let family = crate::portal::family(&mut tx, current.person_id).await?;
    let entities: Vec<Uuid> = sqlx::query_scalar("select id from legal_entity order by name")
        .fetch_all(&mut *tx)
        .await?;
    let mut out = vec![];
    for entity in entities {
        let Some(code) = latest_code(&mut tx, entity).await? else {
            continue;
        };
        let due: Vec<Uuid> = sqlx::query_scalar(&format!(
            "select r.person_id from ({REQUIRED}) r where r.person_id = any($3) and not {ACCEPTED}"
        ))
        .bind(entity)
        .bind(code.id)
        .bind(family.iter().map(|p| p.id).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await?;
        for p in family.iter().filter(|p| due.contains(&p.id)) {
            out.push(PortalConduct {
                person_id: p.id,
                person_name: format!("{} {}", p.first_name, p.last_name),
                code: code.clone(),
            });
        }
    }
    tx.commit().await?;
    Ok(Json(out))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PortalAcceptInput {
    pub conduct_code_id: Uuid,
    pub person_id: Uuid,
}

/// Accetta il codice per sé o per un minore di cui si è tutori. Basta l'accesso.
#[utoipa::path(post, path = "/portal/conduct/accept", tag = "safeguarding", request_body = PortalAcceptInput,
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn portal_accept(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(a): Json<PortalAcceptInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    crate::portal::visible(&mut tx, current.person_id, a.person_id).await?;
    accept(
        &mut tx,
        a.conduct_code_id,
        a.person_id,
        "portal",
        current.id,
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ReportChannel {
    pub legal_entity_id: Uuid,
    pub legal_entity_name: String,
    pub officer_name: String,
    pub contact_email: Option<String>,
    /// Chi accede è il responsabile di questa entità: legge le segnalazioni.
    pub is_officer: bool,
}

/// A chi si può segnalare: le entità con un responsabile in carica. Basta l'accesso.
#[utoipa::path(get, path = "/portal/safeguarding", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<ReportChannel>)))]
pub async fn channels(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<ReportChannel>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let rows = sqlx::query_as(
        "select e.id as legal_entity_id, e.name as legal_entity_name, p.first_name || ' ' || p.last_name as officer_name,
                coalesce(o.contact_email, p.email) as contact_email, o.person_id = $1 as is_officer
         from safeguarding_officer o
         join legal_entity e on e.tenant_id = o.tenant_id and e.id = o.legal_entity_id
         join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
         where o.valid_to is null order by e.name",
    )
    .bind(current.person_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ReportInput {
    pub legal_entity_id: Uuid,
    pub body: String,
    /// Senza nome: non si conserva chi scrive.
    pub anonymous: bool,
}

/// Invia una segnalazione riservata al responsabile dell'entità, che riceve un'email senza il
/// contenuto. Basta l'accesso.
#[utoipa::path(post, path = "/portal/safeguarding-reports", tag = "safeguarding", request_body = ReportInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn submit_report(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(r): Json<ReportInput>,
) -> Result<StatusCode, AppError> {
    if r.body.trim().is_empty() {
        return Err(invalid("testo"));
    }
    let mut tx = current.begin(&state.pool).await?;
    let officer: Option<(Uuid, Option<String>, String, String)> = sqlx::query_as(
        "select o.person_id, coalesce(o.contact_email, p.email), p.first_name, e.name
         from safeguarding_officer o
         join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
         join legal_entity e on e.tenant_id = o.tenant_id and e.id = o.legal_entity_id
         where o.legal_entity_id = $1 and o.valid_to is null",
    )
    .bind(r.legal_entity_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((officer, email, first_name, entity)) = officer else {
        return Err(invalid("l'entità non ha un responsabile"));
    };
    let enc = crypto::encrypt(
        &mut tx,
        &state.master_key,
        current.tenant.id,
        REPORT_CONTEXT,
        r.body.trim().as_bytes(),
    )
    .await?;
    sqlx::query(
        "insert into safeguarding_report (legal_entity_id, reporter_person_id, body_enc) values ($1, $2, $3)",
    )
    .bind(r.legal_entity_id)
    .bind((!r.anonymous).then_some(current.person_id))
    .bind(enc)
    .execute(&mut *tx)
    .await?;
    if let Some(email) = email {
        enqueue_email(
            &mut tx,
            NewEmail {
                person_id: Some(officer),
                recipient: &email,
                template: "safeguarding-report",
                locale: &current.tenant.default_locale,
                payload: json!({"name": first_name, "entity": entity, "tenant": current.tenant.name}),
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Report {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub legal_entity_name: String,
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
pub async fn reports(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Report>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let rows = sqlx::query_as(&format!(
        "{MINE} order by r.status = 'closed', r.submitted_at desc"
    ))
    .bind(current.person_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Legge una segnalazione: la lettura va nell'audit. Solo il responsabile in carica.
#[utoipa::path(get, path = "/safeguarding-reports/{id}", tag = "safeguarding", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = ReportDetail), (status = 404, body = ErrorBody)))]
pub async fn read_report(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<ReportDetail>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let report: Report = sqlx::query_as(&format!("{MINE} where r.id = $2"))
        .bind(current.person_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let enc: Vec<u8> = sqlx::query_scalar("select body_enc from safeguarding_report where id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let body = String::from_utf8(
        crypto::decrypt(
            &mut tx,
            &state.master_key,
            current.tenant.id,
            REPORT_CONTEXT,
            &enc,
        )
        .await?,
    )
    .map_err(|e| AppError::Internal(e.to_string()))?;
    sqlx::query(
        "insert into audit_log (account_id, action, entity, entity_id) values ($1, 'read', 'safeguarding_report', $2)",
    )
    .bind(current.id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(ReportDetail { report, body }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ReportStatus {
    /// `in_progress` o `closed`.
    pub status: String,
}

/// Prende in carico o chiude una segnalazione. Solo il responsabile in carica.
#[utoipa::path(post, path = "/safeguarding-reports/{id}/status", tag = "safeguarding", params(("id" = Uuid, Path)),
    request_body = ReportStatus, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn report_status(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(s): Json<ReportStatus>,
) -> Result<StatusCode, AppError> {
    if !["in_progress", "closed"].contains(&s.status.as_str()) {
        return Err(invalid("stato"));
    }
    let mut tx = current.begin(&state.pool).await?;
    let done = sqlx::query(
        "update safeguarding_report r set status = $3, handled_by_person_id = $1
         where r.id = $2 and exists (select 1 from safeguarding_officer o where o.legal_entity_id = r.legal_entity_id
                                       and o.valid_to is null and o.person_id = $1)",
    )
    .bind(current.person_id)
    .bind(id)
    .bind(&s.status)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    sqlx::query(
        "insert into audit_log (account_id, action, entity, entity_id, after) values ($1, 'update', 'safeguarding_report', $2, $3)",
    )
    .bind(current.id)
    .bind(id)
    .bind(json!({"status": s.status}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
