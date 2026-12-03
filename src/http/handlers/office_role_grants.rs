//! I ruoli del gestionale che una carica concede.

use crate::http::Valid;
use crate::sql::Fetch as _;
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
    // SQL: `update … from` l'elenco, che fonde i ruoli (`text[]` come jsonb) negli attributi della voce
    let done = crate::sql::query(
        "update option_item i set attrs = i.attrs || jsonb_build_object('grants_roles', to_jsonb($2::text[]))
         from option_list l where l.tenant_id = i.tenant_id and l.id = i.option_list_id and l.code = 'office_roles' and i.code = $1",
    )
    .bind(&code)
    .bind(&g.roles).exec()
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
