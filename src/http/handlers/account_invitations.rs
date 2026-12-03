//! Inviti: la segreteria dà un account a una persona, che lo attiva scegliendo la password (link
//! valido 7 giorni).

use crate::http::Valid;
use axum::http::{HeaderMap, StatusCode};
use axum_extra::extract::CookieJar;
use laravel::db::{self, col, values};
use laravel::http::{Created, Json};
use laravel::prelude::Inject;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::accounts::{
    Purpose, account_of, check_password, consume, forget_invites, hash_password_blocking, invited,
    issue,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::password_resets::NewPasswordRequest;
use crate::models;
use crate::permissions::ACCOUNT_INVITE;
use crate::sql::Fetch as _;
use crate::tenancy::{Tenant, origin};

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
        Some(account) => account.id,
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

/// Accetta l'invito scegliendo la password: l'account diventa attivo e si entra subito.
#[utoipa::path(post, path = "/auth/invitation/accept", tag = "auth", request_body = NewPasswordRequest,
    responses((status = 204, description = "Account attivo, cookie di sessione impostato"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`, `auth.password_too_short`")))]
pub async fn accept(
    _tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Json(req): Json<NewPasswordRequest>,
) -> laravel::Result<(CookieJar, StatusCode)> {
    check_password(&req.password)?;
    let hash = hash_password_blocking(req.password).await?;
    let account_id = consume(&req.token, Purpose::Invite).await?;
    // SQL: `set_config` dell'autore per l'audit
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account_id.to_string())
        .exec()
        .await?;
    let activated = db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("invited"))
        .update(values! {
            password_hash: hash,
            status: "active",
            email_verified_at: db::raw!("now()"),
        })
        .await?;
    if activated == 0 {
        return Err(AppError::TokenInvalid.into());
    }
    events::emit("account.activated", "account", account_id, json!({})).await?;
    crate::auth::log_in(&auth, account_id).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}
