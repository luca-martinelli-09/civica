//! Richieste di documenti dal portale (analisi §17.8): la famiglia chiede un attestato di frequenza
//! per un'iscrizione viva, o il riepilogo per il 730 di un anno (delle spese pagate da chi chiede);
//! la segreteria lo approva e il PDF nasce dal suo modello (`attestato-frequenza`, `riepilogo-730`)
//! con il QR della verifica pubblica, o lo respinge con un motivo. Chi ha chiesto riceve un'email.

use crate::http::Query;
use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{DocumentRequest as Request, DocumentRequestPolicy, RequestStatus};
use crate::pagination::{Page, PageQuery};

const TEMPLATE: &str = "attestato-frequenza";

pub(crate) fn invalid(why: impl Into<String>) -> AppError {
    AppError::RequestInvalid(why.into())
}

pub use crate::actions::data::document_requests::{DocumentRequest, DocumentRequestSort};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DocumentRequestQuery {
    /// `requested`, `approved`, `rejected`; senza, tutte.
    #[param(nullable)]
    pub status: Option<String>,
    /// `attendance` o `tax_summary`.
    pub kind: Option<String>,
    /// Cerca nel nome della persona (ogni parola).
    pub q: Option<String>,
    /// Richieste dal giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Richieste fino al giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Ordine; predefinito: quelle in attesa per prime, poi le più recenti.
    #[param(nullable, inline)]
    pub sort: Option<DocumentRequestSort>,
}

/// Le richieste di documenti, a pagine. Permesso `person.read`.
#[utoipa::path(get, path = "/document-requests", tag = "documents", params(DocumentRequestQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<DocumentRequest>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<DocumentRequestQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<DocumentRequest>>> {
    current
        .authorize(DocumentRequestPolicy::view_any, ())
        .await?;
    let day = |d: Option<laravel::time::civil::Date>| d.map(crate::support::time::to_naive);
    let (rows, total) = crate::actions::data::document_requests::list(
        &current.tenant.default_locale,
        &crate::actions::data::document_requests::DocumentRequestFilters {
            status: q.status.as_deref(),
            kind: q.kind.as_deref(),
            q: q.q.as_deref(),
            from: day(q.from),
            to: day(q.to),
            sort: q.sort,
        },
        &page,
    )
    .await?;
    Ok(Json(page.wrap(rows, total)))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
// la richiesta si legge bloccata (`for update`) e solo se in attesa: niente binding del modello
pub async fn decide(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(d): Valid<DocumentRequestDecision>,
) -> laravel::Result<NoContent> {
    let reason = d
        .reason
        .map(|r| r.trim().to_owned())
        .filter(|r| !r.is_empty());
    if !d.approve && reason.is_none() {
        return Err(invalid("serve il motivo").into());
    }
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    current.authorize(DocumentRequestPolicy::update, ()).await?;
    let (person, purpose, offer, section, since, requester, kind, year) =
        crate::actions::data::document_requests::lock_open(id)
            .await?
            .ok_or(AppError::NotFound)?;
    let document = if d.approve {
        let (template, extra) = match (kind.as_str(), year) {
            ("tax_summary", Some(year)) => (
                crate::actions::fiscal::TAX_TEMPLATE,
                crate::actions::fiscal::tax_document_data(
                    person,
                    year,
                    &current.tenant.default_locale,
                )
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
            crate::actions::document_templates::issue_verifiable(
                &current, template, person, extra, &origin,
            )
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
    let to = crate::actions::data::document_requests::requester_contact(requester).await?;
    if let Some((to, email, name)) = to {
        enqueue_email(NewEmail {
            source: None,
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
    Ok(NoContent)
}
