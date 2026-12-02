//! Safeguarding (analisi M11, D.Lgs. 39/2021 art. 16): il responsabile della protezione di ogni
//! entità, il codice di condotta a versioni con l'accettazione di staff e tesserati (e l'elenco
//! di chi manca), le segnalazioni riservate. Una segnalazione la legge solo il responsabile in
//! carica, nemmeno l'amministratore: il testo è cifrato con la chiave dell'ente, ogni lettura va
//! nell'audit, e quella anonima non conserva né la persona né l'account di chi scrive.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{
    self, LegalEntity, SafeguardingOfficer as Appointed, SafeguardingPolicy, SafeguardingReport,
};
use crate::support::time::to_naive;

const REPORT_CONTEXT: &str = "safeguarding_report.body";

fn invalid(why: impl Into<String>) -> AppError {
    AppError::SafeguardingInvalid(why.into())
}

#[derive(Serialize, utoipa::ToSchema)]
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

/// Il responsabile in carica dell'entità, con la persona.
pub(crate) async fn officer_of(entity: Uuid) -> laravel::Result<Option<Appointed>> {
    Appointed::query()
        .filter(Appointed::legal_entity_id.eq(entity) & Appointed::valid_to.is_null())
        .with(Appointed::person)
        .first()
        .await
}

impl From<models::ConductCode> for ConductCode {
    fn from(c: models::ConductCode) -> Self {
        ConductCode {
            id: c.id,
            legal_entity_id: c.legal_entity_id,
            version: c.version,
            title: c.title,
            body: c.body,
            published_on: to_naive(c.published_on),
            renew_months: c.renew_months,
        }
    }
}

pub(crate) async fn latest_code(entity: Uuid) -> laravel::Result<Option<ConductCode>> {
    use models::ConductCode as Code;
    Ok(Code::query()
        .filter(Code::legal_entity_id.eq(entity))
        .order_by(Code::version.desc())
        .first()
        .await?
        .map(ConductCode::from))
}

/// Responsabile e codice in vigore di ogni entità. Permesso `safeguarding.manage`.
#[utoipa::path(get, path = "/safeguarding", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<EntitySafeguarding>)))]
pub async fn overview(current: CurrentAccount) -> Result<Json<Vec<EntitySafeguarding>>, AppError> {
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    let entities = LegalEntity::query()
        .order_by(LegalEntity::name)
        .get()
        .await?;
    let mut out = Vec::with_capacity(entities.len());
    for entity in entities {
        let officer = officer_of(entity.id).await?.map(|o| Officer {
            contact_email: o.contact(),
            person_name: format!("{} {}", o.person.first_name, o.person.last_name),
            id: o.id,
            person_id: o.person_id,
            valid_from: to_naive(o.valid_from),
            public: o.public,
        });
        out.push(EntitySafeguarding {
            legal_entity_id: entity.id,
            legal_entity_name: entity.name,
            officer,
            code: latest_code(entity.id).await?,
        });
    }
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
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/safeguarding-officer", tag = "safeguarding",
    params(("legal_entity" = Uuid, Path)), request_body = OfficerInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn set_officer(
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
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    let current_one = Appointed::query()
        .filter(Appointed::legal_entity_id.eq(entity) & Appointed::valid_to.is_null());
    let same = current_one
        .clone()
        .filter(Appointed::person_id.eq(o.person_id))
        .first()
        .await?;
    if let Some(mut same) = same {
        update!(same {
            contact_email: email,
            public: o.public,
        })
        .await?;
    } else {
        current_one
            .update_values(values! { valid_to: db::raw!("current_date") })
            .await?;
        create!(Appointed {
            legal_entity_id: entity,
            person_id: o.person_id,
            contact_email: email,
            public: o.public,
        })
        .await?;
    }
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
#[utoipa::path(post, path = "/legal-entities/{legal_entity}/conduct-codes", tag = "safeguarding",
    params(("legal_entity" = Uuid, Path)), request_body = ConductCodeInput, security(("session" = [])),
    responses((status = 201, body = ConductCode), (status = 400, body = ErrorBody)))]
pub async fn publish_code(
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
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    // SQL: la versione successiva nella stessa istruzione dell'inserimento
    let code: ConductCode = crate::sql::query(
        "insert into conduct_code (legal_entity_id, version, title, body, renew_months)
         values ($1, coalesce((select max(version) from conduct_code where legal_entity_id = $1), 0) + 1, $2, $3, $4)
         returning id, legal_entity_id, version, title, body, published_on, renew_months",
    )
    .bind(entity)
    .bind(c.title.trim())
    .bind(c.body.trim())
    .bind(c.renew_months).one()
    .await?;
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
    current: CurrentAccount,
    Query(q): Query<PendingQuery>,
) -> Result<Json<Vec<PendingConduct>>, AppError> {
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    let Some(code) = latest_code(q.legal_entity_id).await? else {
        return Ok(Json(vec![]));
    };
    // SQL: chi deve accettare (`REQUIRED`, `union all` con `array_agg`) e chi non l'ha fatto
    let rows = crate::sql::query_built(&format!(
        "select r.person_id, p.first_name || ' ' || p.last_name as person_name, r.reasons,
                (select max(a.accepted_at) from conduct_acceptance a join conduct_code c on c.tenant_id = a.tenant_id and c.id = a.conduct_code_id
                 where a.person_id = r.person_id and c.legal_entity_id = $1) as last_accepted_at
         from ({REQUIRED}) r join person p on p.tenant_id = app_tenant() and p.id = r.person_id
         where p.deleted_at is null and not {ACCEPTED}
         order by p.last_name, p.first_name"
    ))
    .bind(q.legal_entity_id)
    .bind(code.id).all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AcceptanceInput {
    pub conduct_code_id: Uuid,
}

/// Registra l'accettazione firmata su carta. Permesso `safeguarding.manage`.
#[utoipa::path(post, path = "/persons/{person}/conduct-acceptance", tag = "safeguarding",
    params(("person" = Uuid, Path)), request_body = AcceptanceInput, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn record_acceptance(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(a): Json<AcceptanceInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    accept(a.conduct_code_id, person, "paper", current.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn accept(code: Uuid, person: Uuid, channel: &str, account: Uuid) -> Result<(), AppError> {
    // un codice (o una persona) che non c'è: la chiave esterna lo rifiuta
    create!(models::ConductAcceptance {
        conduct_code_id: code,
        person_id: person,
        channel,
        recorded_by_account_id: account,
    })
    .await
    .map_err(|e| match crate::sql::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?;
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
pub async fn portal_conduct(current: CurrentAccount) -> Result<Json<Vec<PortalConduct>>, AppError> {
    let family = crate::portal::family(current.person_id).await?;
    let entities = LegalEntity::query()
        .order_by(LegalEntity::name)
        .pluck(LegalEntity::id)
        .await?;
    let mut out = vec![];
    for entity in entities {
        let Some(code) = latest_code(entity).await? else {
            continue;
        };
        // SQL: chi deve accettare (`REQUIRED`) e chi non l'ha fatto (`ACCEPTED`)
        let due: Vec<Uuid> = crate::sql::query_built(&format!(
            "select r.person_id from ({REQUIRED}) r where r.person_id = any($3) and not {ACCEPTED}"
        ))
        .bind(entity)
        .bind(code.id)
        .bind(family.iter().map(|p| p.id).collect::<Vec<_>>())
        .scalar_all()
        .await?;
        for p in family.iter().filter(|p| due.contains(&p.id)) {
            out.push(PortalConduct {
                person_id: p.id,
                person_name: format!("{} {}", p.first_name, p.last_name),
                code: code.clone(),
            });
        }
    }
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
    current: CurrentAccount,
    Json(a): Json<PortalAcceptInput>,
) -> Result<StatusCode, AppError> {
    crate::portal::visible(current.person_id, a.person_id).await?;
    accept(a.conduct_code_id, a.person_id, "portal", current.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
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
pub async fn channels(current: CurrentAccount) -> Result<Json<Vec<ReportChannel>>, AppError> {
    let me = current.person_id;
    let rows = db::table("safeguarding_officer as o")
        .join(
            "legal_entity as e",
            col("e.id").eq(col("o.legal_entity_id")),
        )
        .join("person as p", col("p.id").eq(col("o.person_id")))
        .select(["e.id as legal_entity_id", "e.name as legal_entity_name"])
        .add_select([
            db::raw!("p.first_name || ' ' || p.last_name").alias("officer_name"),
            db::raw!("coalesce(o.contact_email, p.email)").alias("contact_email"),
            db::raw!("o.person_id = {me}").alias("is_officer"),
        ])
        .filter(col("o.valid_to").is_null())
        .order_by("e.name")
        .get()
        .await?;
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
    let Some(officer) = officer_of(r.legal_entity_id).await? else {
        return Err(invalid("l'entità non ha un responsabile"));
    };
    let entity = LegalEntity::find_or_fail(r.legal_entity_id).await?.name;
    let (email, first_name) = (officer.contact(), officer.person.first_name.clone());
    let enc = crypto::encrypt(
        &state.master_key,
        current.tenant.id,
        REPORT_CONTEXT,
        r.body.trim().as_bytes(),
    )
    .await?;
    create!(SafeguardingReport {
        legal_entity_id: r.legal_entity_id,
        reporter_person_id: (!r.anonymous).then_some(current.person_id),
        body_enc: enc,
    })
    .await?;
    if let Some(email) = email {
        enqueue_email(NewEmail {
            person_id: Some(officer.person_id),
            recipient: &email,
            template: "safeguarding-report",
            locale: &current.tenant.default_locale,
            payload: json!({"name": first_name, "entity": entity, "tenant": current.tenant.name}),
        })
        .await?;
    }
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
pub async fn reports(current: CurrentAccount) -> Result<Json<Vec<Report>>, AppError> {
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
pub async fn read_report(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<ReportDetail>, AppError> {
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ReportStatus {
    /// `in_progress` o `closed`.
    pub status: String,
}

/// Prende in carico o chiude una segnalazione. Solo il responsabile in carica.
#[utoipa::path(post, path = "/safeguarding-reports/{safeguarding_report}/status", tag = "safeguarding", params(("safeguarding_report" = Uuid, Path)),
    request_body = ReportStatus, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn report_status(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(s): Json<ReportStatus>,
) -> Result<StatusCode, AppError> {
    if !["in_progress", "closed"].contains(&s.status.as_str()) {
        return Err(invalid("stato"));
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
        return Err(AppError::NotFound);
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
    Ok(StatusCode::NO_CONTENT)
}
