//! Approvazione o rifiuto di un rimborso spese.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, StaffPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ClaimDecision {
    pub approve: bool,
    /// Obbligatorio per respingere.
    pub reason: Option<String>,
}

/// Approva o respinge un rimborso; approvato, entra nella prossima distinta. Permesso
/// `payout.manage`.
#[utoipa::path(post, path = "/expense-claims/{expense_claim}/decision", tag = "staff", params(("expense_claim" = Uuid, Path)),
    request_body = ClaimDecision, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<ClaimDecision>,
) -> laravel::Result<NoContent> {
    let reason = d.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
    if !d.approve && reason.is_none() {
        return Err(AppError::StaffInvalid("il motivo per respingere".into()).into());
    }
    current.authorize(StaffPolicy::pay, ()).await?;
    use models::ExpenseClaim as Claim;
    // il proprio rimborso lo decide un altro; l'amministratore può, un'associazione ne ha spesso uno
    let own = Claim::query()
        .filter(Claim::id.eq(id) & Claim::person_id.eq(current.person_id))
        .exists()
        .await?;
    if own && !crate::permissions::is_admin(current.id).await? {
        return Err(AppError::Forbidden(crate::permissions::PAYOUT_MANAGE).into());
    }
    let done = update!(Claim::query().filter(Claim::id.eq(id) & Claim::status.eq("submitted")) {
        status: if d.approve { "approved" } else { "rejected" },
        rejection_reason: reason,
        decided_by_account_id: current.id,
        decided_at: laravel::now(),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
