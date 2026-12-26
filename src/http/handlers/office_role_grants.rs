//! I ruoli del gestionale che una carica concede.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};

use crate::actions::governance::ensure_defaults;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, GovernancePolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OfficeGrants {
    /// Chiavi dei ruoli del gestionale.
    pub roles: Vec<String>,
}

/// I ruoli che una carica concede (es. il presidente amministra il gestionale). Valgono per le
/// nomine successive. Permesso `governance.manage` e `role.manage`.
#[utoipa::path(put, path = "/governance/office-roles/{code}/grants", tag = "governance", params(("code" = String, Path)),
    request_body = OfficeGrants, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(code): Params<String>,
    Valid(g): Valid<OfficeGrants>,
) -> laravel::Result<NoContent> {
    current.authorize(GovernancePolicy::manage, ()).await?;
    current.require(crate::permissions::ROLE_MANAGE).await?;
    ensure_defaults(&current.tenant.default_locale).await?;
    let known = models::Role::query()
        .filter(models::Role::key.is_in(g.roles.clone()))
        .count()
        .await?;
    if known as usize != g.roles.len() {
        return Err(AppError::GovernanceInvalid("ruoli sconosciuti".into()).into());
    }
    let ids = models::Role::query()
        .filter(models::Role::key.is_in(g.roles.clone()))
        .pluck(models::Role::id)
        .await?;
    crate::permissions::may_give_roles(current.id, &ids).await?;
    let done = crate::actions::data::office_role_grants::set_grants(&code, &g.roles).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
