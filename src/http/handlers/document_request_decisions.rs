//! La decisione su una richiesta di documento: la segreteria la approva (nasce il documento dal
//! suo modello) o la respinge con un motivo; chi l'ha fatta riceve un'email.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::document_requests::invalid;
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{DocumentRequest as Request, DocumentRequestPolicy, RequestStatus};

const TEMPLATE: &str = "attestato-frequenza";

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
pub async fn store(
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
    decide(&current, &origin, id, d.approve, reason).await?;
    Ok(NoContent)
}

/// Approva o respinge una richiesta aperta (il motivo è già controllato); lo usa anche la
/// decisione in blocco.
pub(crate) async fn decide(
    current: &CurrentAccount,
    origin: &str,
    id: Uuid,
    approve: bool,
    reason: Option<String>,
) -> Result<(), AppError> {
    let (person, purpose, offer, section, since, requester, kind, year) =
        crate::actions::data::document_requests::lock_open(id)
            .await?
            .ok_or(AppError::NotFound)?;
    let document = if approve {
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
                current, template, person, extra, &origin,
            )
            .await?,
        )
    } else {
        None
    };
    update!(Request::query().filter(Request::id.eq(id)) {
        status: if approve {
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
            template: if approve {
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
    Ok(())
}
