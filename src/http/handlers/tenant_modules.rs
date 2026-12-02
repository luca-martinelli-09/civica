//! I moduli del menu che l'ente non usa.

use laravel::http::NoContent;
use laravel::prelude::Valid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::STRUCTURE_MANAGE;
use crate::sql::Fetch as _;

/// Moduli che si possono togliere dal menu, se l'ente non li usa.
pub const MODULES: [&str; 13] = [
    "members",
    "groups",
    "register",
    "bookings",
    "inventory",
    "staff",
    "safeguarding",
    "dunning",
    "bank",
    "cash",
    "section_revenue",
    "invoicing",
    "integrations",
];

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
    // SQL: `hidden_modules` è un array di testo, che i valori del query builder non legano
    crate::sql::query("update platform.tenant set hidden_modules = $2 where id = $1")
        .bind(current.tenant.id)
        .bind(&s.hidden)
        .exec()
        .await?;
    Ok(NoContent)
}
