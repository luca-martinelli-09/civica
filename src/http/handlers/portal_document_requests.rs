//! Le richieste di documenti dal portale: la famiglia chiede un attestato di frequenza per
//! un'iscrizione viva, o il riepilogo per il 730 di un anno.

use laravel::db::{self, col};
use laravel::http::{Created, Json};
use laravel::model::create;
use laravel::prelude::Valid;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::document_requests::{DocumentRequest, ROWS, invalid};
use crate::models::{DocumentRequest as Request, RequestKind};
use crate::sql::Fetch as _;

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
    pub people: Vec<crate::actions::portal::PortalPerson>,
}

/// Le richieste della famiglia e le iscrizioni vive per cui farne. Basta l'accesso.
#[utoipa::path(get, path = "/portal/document-requests", tag = "portal", security(("session" = [])),
    responses((status = 200, body = PortalRequests)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<PortalRequests>> {
    let people = crate::actions::portal::family(current.person_id).await?;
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(r): Valid<DocumentRequestInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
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
            crate::actions::portal::visible(current.person_id, person).await?;
            if !live {
                return Err(invalid("l'iscrizione non è in corso").into());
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
            crate::actions::portal::visible(current.person_id, person).await?;
            let year = r.year.ok_or_else(|| invalid("serve l'anno"))?;
            // si chiede solo un riepilogo che c'è: le spese pagate da quella persona in quell'anno
            crate::actions::fiscal::tax_document_data(person, year, &current.tenant.default_locale)
                .await?;
            (RequestKind::TaxSummary, person, None, Some(year))
        }
        _ => return Err(invalid("tipo di documento").into()),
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
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}
