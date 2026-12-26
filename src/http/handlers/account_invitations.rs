//! Inviti: la segreteria dà un account a una persona, che lo attiva scegliendo la password (link
//! valido 7 giorni).

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::Inject;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::accounts::{Purpose, account_of, forget_invites, invited, issue};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models;
use crate::permissions::ACCOUNT_INVITE;
use crate::tenancy::origin;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct InvitationRequest {
    /// Persona dell'ente a cui dare un account; deve avere un'email.
    pub person_id: Uuid,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Invitation {
    pub account_id: Uuid,
}

/// Invita una persona: crea l'account (se manca) e le manda il link per scegliere la password,
/// valido 7 giorni. Un nuovo invito sostituisce il precedente. Permesso `account.invite`.
#[utoipa::path(post, path = "/accounts/invitations", tag = "accounts", request_body = InvitationRequest,
    security(("session" = [])),
    responses((status = 201, body = Invitation),
              (status = 400, body = ErrorBody, description = "`person.without_email`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`: persona inesistente"),
              (status = 409, body = ErrorBody, description = "`account.already_active`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(req): Valid<InvitationRequest>,
) -> laravel::Result<Created<Invitation>> {
    current.require(ACCOUNT_INVITE).await?;
    let email = models::Person::find_or_fail(req.person_id)
        .await?
        .email
        .filter(|e| !e.trim().is_empty())
        .ok_or(AppError::PersonWithoutEmail)?;
    let account_id = match account_of(req.person_id).await? {
        Some(account) if account.status != "invited" => {
            return Err(AppError::AccountAlreadyActive.into());
        }
        Some(account) => {
            // l'email della persona può essere stata corretta dopo il primo invito
            let email = email.trim();
            if crate::actions::data::account_email_changes::taken(email, account.id).await? {
                return Err(AppError::EmailTaken.into());
            }
            crate::actions::data::account_invitations::set_email(account.id, email).await?;
            account.id
        }
        None => invited(req.person_id, email.trim()).await?,
    };
    // l'invito parte sempre: è un'azione esplicita della segreteria
    forget_invites(account_id).await?;
    issue(
        &current.tenant,
        account_id,
        Purpose::Invite,
        &origin(&headers, state.secure_cookies),
    )
    .await?;
    events::emit(
        "account.invited",
        "account",
        account_id,
        json!({ "person_id": req.person_id }),
    )
    .await?;
    Ok(Created(Invitation { account_id }))
}
