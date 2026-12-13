//! L'impostazione della registrazione delle famiglie dal portale: accesa o spenta.

use crate::http::Valid;
use laravel::http::NoContent;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::STRUCTURE_MANAGE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FamilySignupSetting {
    pub enabled: bool,
}

/// Accende o spegne la registrazione delle famiglie dal portale. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/family-signup", tag = "portal", request_body = FamilySignupSetting,
    security(("session" = [])), responses((status = 204), (status = 403, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Valid(s): Valid<FamilySignupSetting>,
) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    crate::actions::data::family_signups::set_enabled(current.tenant.id, s.enabled).await?;
    Ok(NoContent)
}
