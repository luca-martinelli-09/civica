//! I moduli del menu che l'ente non usa.

use crate::http::Valid;
use laravel::http::NoContent;

use crate::actions::tenant_modules::MODULES;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::STRUCTURE_MANAGE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ModulesSetting {
    /// Moduli nascosti dal menu; vuoto = tutti visibili.
    pub hidden: Vec<String>,
}

/// Nasconde dal menu del gestionale i moduli che l'ente non usa. Le pagine e le API restano:
/// è ordine, non un permesso. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/modules", tag = "structure", request_body = ModulesSetting,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`structure.module_unknown`"),
              (status = 403, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Valid(s): Valid<ModulesSetting>,
) -> laravel::Result<NoContent> {
    if s.hidden.iter().any(|m| !MODULES.contains(&m.as_str())) {
        return Err(AppError::ModuleUnknown.into());
    }
    current.require(STRUCTURE_MANAGE).await?;
    crate::actions::data::tenant_modules::set_hidden(current.tenant.id, &s.hidden).await?;
    Ok(NoContent)
}
