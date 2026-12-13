//! L'esito di una richiesta di un bene dal portale: evasa o rifiutata, con una nota per la famiglia.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::inventory::invalid;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, InventoryPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LoanRequestDecision {
    /// `fulfilled` o `rejected`.
    pub status: String,
    pub note: Option<String>,
}

/// Segna la richiesta come evasa o rifiutata, con una nota per la famiglia. Permesso `loan.manage`.
#[utoipa::path(post, path = "/loan-requests/{loan_request}/decision", tag = "inventory", params(("loan_request" = Uuid, Path)),
    request_body = LoanRequestDecision, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<LoanRequestDecision>,
) -> laravel::Result<NoContent> {
    if !["fulfilled", "rejected"].contains(&d.status.as_str()) {
        return Err(invalid("esito: evasa o rifiutata").into());
    }
    let note = d.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > 1000) {
        return Err(invalid("nota troppo lunga").into());
    }
    current.authorize(InventoryPolicy::lend, ()).await?;
    let open = models::LoanRequest::query()
        .filter(models::LoanRequest::id.eq(id) & models::LoanRequest::status.eq("open"));
    let done = update!(open {
        status: &d.status,
        decision_note: note.map(str::to_owned),
        decided_at: laravel::now(),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
