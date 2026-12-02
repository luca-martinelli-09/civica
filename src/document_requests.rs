//! Richieste di documenti dal portale (analisi §17.8): la famiglia chiede un attestato di frequenza
//! per un'iscrizione viva, o il riepilogo per il 730 di un anno (delle spese pagate da chi chiede);
//! la segreteria lo approva e il PDF nasce dal suo modello (`attestato-frequenza`, `riepilogo-730`)
//! con il QR della verifica pubblica, o lo respinge con un motivo. Chi ha chiesto riceve un'email.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, NaiveDate, Utc};
use laravel::auth::Authorizable as _;
use laravel::db::{self, col};
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{
    DocumentRequest as Request, DocumentRequestPolicy, RequestKind, RequestStatus,
};

const TEMPLATE: &str = "attestato-frequenza";

fn invalid(why: impl Into<String>) -> AppError {
    AppError::RequestInvalid(why.into())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DocumentRequest {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub offer_name: Option<String>,
    /// `attendance_certificate` o `tax_summary`.
    pub kind: String,
    /// Anno del riepilogo per il 730.
    pub year: Option<i16>,
    pub purpose: Option<String>,
    /// `requested`, `approved`, `rejected`.
    pub status: String,
    pub rejection_reason: Option<String>,
    pub issued_document_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

const ROWS: &str = "select r.id, r.person_id, p.first_name || ' ' || p.last_name as person_name,
        coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') as offer_name, r.kind, r.year, r.purpose, r.status,
        r.rejection_reason, r.issued_document_id, r.created_at
     from document_request r
     join person p on p.tenant_id = r.tenant_id and p.id = r.person_id
     left join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
     left join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id";

/// Un'iscrizione per cui si può chiedere l'attestato.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RequestableEnrollment {
    pub enrollment_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub offer_name: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalRequests {
    pub requests: Vec<DocumentRequest>,
    pub enrollments: Vec<RequestableEnrollment>,
    /// Chi accede e i minori che segue: per chi si chiede il riepilogo per il 730.
    pub people: Vec<crate::portal::PortalPerson>,
}

/// Le richieste della famiglia e le iscrizioni vive per cui farne. Basta l'accesso.
#[utoipa::path(get, path = "/portal/document-requests", tag = "portal", security(("session" = [])),
    responses((status = 200, body = PortalRequests)))]
pub async fn portal_list(current: CurrentAccount) -> Result<Json<PortalRequests>, AppError> {
    let people = crate::portal::family(current.person_id).await?;
    let family: Vec<Uuid> = people.iter().map(|p| p.id).collect();
    // SQL: join con persona, iscrizione e offerta, nome dell'offerta dal jsonb i18n
    let requests = crate::sql::query_built(&format!(
        "{ROWS} where r.person_id = any($2) order by r.created_at desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(&family)
    .all()
    .await?;
    // SQL: join con persona e offerta, nome dell'offerta dal jsonb i18n
    let enrollments = crate::sql::query(
        "select e.id as enrollment_id, e.person_id, p.first_name || ' ' || p.last_name as person_name,
                coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') as offer_name
         from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
         where e.person_id = any($2) and e.status = any($3)
         order by person_name, offer_name",
    )
    .bind(&current.tenant.default_locale)
    .bind(&family)
    .bind(crate::models::Enrollment::ATTENDING.to_vec())
    .all()
    .await?;
    Ok(Json(PortalRequests {
        requests,
        enrollments,
        people,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DocumentRequestInput {
    /// `attendance_certificate` (predefinito) o `tax_summary`.
    #[serde(default = "attendance")]
    pub kind: String,
    /// L'iscrizione, per l'attestato.
    #[serde(default)]
    pub enrollment_id: Option<Uuid>,
    /// L'anno, per il riepilogo per il 730.
    #[serde(default)]
    pub year: Option<i16>,
    /// Chi ha pagato, per il riepilogo per il 730: chi accede o un minore che segue (gli incassi
    /// possono essere registrati a nome del figlio); assente = chi accede.
    #[serde(default)]
    pub person_id: Option<Uuid>,
    /// A che cosa serve ("per la scuola").
    pub purpose: Option<String>,
}

fn attendance() -> String {
    "attendance_certificate".into()
}

/// Chiede l'attestato di frequenza di un'iscrizione viva della famiglia, o il riepilogo per il 730
/// di un anno delle spese pagate da una persona della famiglia (che deve averne). Una richiesta
/// uguale ancora in attesa basta: la seconda è rifiutata. Basta l'accesso.
#[utoipa::path(post, path = "/portal/document-requests", tag = "portal", request_body = DocumentRequestInput,
    security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn request(
    current: CurrentAccount,
    Json(r): Json<DocumentRequestInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let (kind, person, enrollment, year) = match r.kind.as_str() {
        "attendance_certificate" => {
            let enrollment = r
                .enrollment_id
                .ok_or_else(|| invalid("serve l'iscrizione"))?;
            let attending = crate::models::Enrollment::ATTENDING;
            let (person, live): (Uuid, bool) = db::table("enrollment")
                .select(["person_id"])
                .add_select([db::raw!("status in ({...attending})").alias("live")])
                .filter(col("id").eq(enrollment))
                .first()
                .await?
                .ok_or(AppError::NotFound)?;
            crate::portal::visible(current.person_id, person).await?;
            if !live {
                return Err(invalid("l'iscrizione non è in corso"));
            }
            (
                RequestKind::AttendanceCertificate,
                person,
                Some(enrollment),
                None,
            )
        }
        "tax_summary" => {
            let person = r.person_id.unwrap_or(current.person_id);
            crate::portal::visible(current.person_id, person).await?;
            let year = r.year.ok_or_else(|| invalid("serve l'anno"))?;
            // si chiede solo un riepilogo che c'è: le spese pagate da quella persona in quell'anno
            crate::fiscal::tax_document_data(person, year, &current.tenant.default_locale).await?;
            (RequestKind::TaxSummary, person, None, Some(year))
        }
        _ => return Err(invalid("tipo di documento")),
    };
    // a cosa serve vale solo per l'attestato
    let purpose = r
        .purpose
        .filter(|_| enrollment.is_some())
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty());
    let id = create!(Request {
        person_id: person,
        enrollment_id: enrollment,
        kind,
        year,
        purpose,
        requested_by_account_id: current.id,
    })
    .await
    // l'indice `document_request_pending`: una sola richiesta uguale in attesa
    .map_err(|e| match crate::sql::is_unique_violation(&e) {
        true => invalid("c'è già una richiesta uguale in attesa"),
        false => e.into(),
    })?
    .id;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct DocumentRequestQuery {
    /// `requested`, `approved`, `rejected`; senza, tutte.
    pub status: Option<String>,
}

/// Le richieste di documenti. Permesso `person.read`.
#[utoipa::path(get, path = "/document-requests", tag = "documents", params(DocumentRequestQuery),
    security(("session" = [])), responses((status = 200, body = Vec<DocumentRequest>)))]
pub async fn list(
    current: CurrentAccount,
    Query(q): Query<DocumentRequestQuery>,
) -> Result<Json<Vec<DocumentRequest>>, AppError> {
    current
        .authorize(DocumentRequestPolicy::view_any, ())
        .await?;
    // SQL: le stesse join di `ROWS`, con le richieste in attesa per prime
    let rows = crate::sql::query_built(&format!(
        "{ROWS} where ($2::text is null or r.status = $2)
         order by r.status = 'requested' desc, r.created_at desc limit 200"
    ))
    .bind(&current.tenant.default_locale)
    .bind(&q.status)
    .all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DocumentRequestDecision {
    pub approve: bool,
    /// Obbligatorio per respingere.
    pub reason: Option<String>,
}

/// Approva (nasce l'attestato) o respinge una richiesta; chi l'ha fatta riceve un'email.
/// Permesso `person.write`.
#[utoipa::path(post, path = "/document-requests/{document_request}/decision", tag = "documents", params(("document_request" = Uuid, Path)),
    request_body = DocumentRequestDecision, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn decide(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(d): Json<DocumentRequestDecision>,
) -> Result<StatusCode, AppError> {
    let reason = d
        .reason
        .map(|r| r.trim().to_owned())
        .filter(|r| !r.is_empty());
    if !d.approve && reason.is_none() {
        return Err(invalid("serve il motivo"));
    }
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    current.authorize(DocumentRequestPolicy::update, ()).await?;
    type Open = (
        Uuid,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<NaiveDate>,
        Uuid,
        String,
        Option<i16>,
    );
    // SQL: `for update of r` su una join a sinistra con iscrizione, offerta e sezione
    let (person, purpose, offer, section, since, requester, kind, year): Open = crate::sql::query(
        "select r.person_id, r.purpose, coalesce(f.name_i18n ->> 'it', f.code), coalesce(s.name_i18n ->> 'it', s.code),
                (e.created_at at time zone 'Europe/Rome')::date, r.requested_by_account_id, r.kind, r.year
         from document_request r
         left join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
         left join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
         left join section s on s.tenant_id = f.tenant_id and s.id = f.section_id
         where r.id = $1 and r.status = 'requested' for update of r",
    )
    .bind(id).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let document = if d.approve {
        let (template, extra) = match (kind.as_str(), year) {
            ("tax_summary", Some(year)) => (
                crate::fiscal::TAX_TEMPLATE,
                crate::fiscal::tax_document_data(person, year, &current.tenant.default_locale)
                    .await?,
            ),
            _ => (
                TEMPLATE,
                json!({
                    "enrollment": {"offer": offer, "section": section, "since": since.map(|d| d.to_string())},
                    "purpose": purpose.map(|p| format!("({p})")).unwrap_or_default(),
                }),
            ),
        };
        Some(
            crate::document_templates::issue_verifiable(&current, template, person, extra, &origin)
                .await?,
        )
    } else {
        None
    };
    update!(Request::query().filter(Request::id.eq(id)) {
        status: if d.approve {
            RequestStatus::Approved
        } else {
            RequestStatus::Rejected
        },
        rejection_reason: reason.clone(),
        issued_document_id: document,
        decided_by_account_id: current.id,
        decided_at: laravel::now().timestamp(),
    })
    .await?;
    let to: Option<(Uuid, String, String)> = db::table("account as a")
        .join(
            "person as p",
            col("p.tenant_id").eq(col("a.tenant_id")) & col("p.id").eq(col("a.person_id")),
        )
        .select(["p.id", "a.email", "p.first_name"])
        .filter(col("a.id").eq(requester))
        .first()
        .await?;
    if let Some((to, email, name)) = to {
        enqueue_email(NewEmail {
            person_id: Some(to),
            recipient: &email,
            template: if d.approve {
                "document-request-ready"
            } else {
                "document-request-rejected"
            },
            locale: &current.tenant.default_locale,
            payload: json!({"name": name, "reason": reason.unwrap_or_default(),
                                "tenant": current.tenant.name}),
        })
        .await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
