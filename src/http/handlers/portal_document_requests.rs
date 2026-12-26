//! Le richieste di documenti dal portale: la famiglia chiede un attestato di frequenza per
//! un'iscrizione viva, o il riepilogo per il 730 di un anno.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::model::create;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::document_requests::DocumentRequest;
use crate::actions::data::portal_document_requests as data;
use crate::actions::data::portal_document_requests::RequestableEnrollment;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::document_requests::invalid;
use crate::models::{DocumentRequest as Request, RequestKind};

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
    let requests = data::requests(&current.tenant.default_locale, &family).await?;
    let enrollments = data::requestable(&current.tenant.default_locale, &family).await?;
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
            let (person, live) = data::enrollment_person(enrollment)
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
        // su una riga sola: finisce nell'attestato
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty());
    if purpose.as_ref().is_some_and(|p| p.chars().count() > 200) {
        return Err(invalid("l'uso del documento è troppo lungo").into());
    }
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
    .map_err(|e| match laravel::db::is_unique_violation(&e) {
        true => invalid("c'è già una richiesta uguale in attesa"),
        false => e.into(),
    })?
    .id;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}
