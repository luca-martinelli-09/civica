//! Lo storico da socio di una persona della famiglia: le quote anno per anno e gli stati.

use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

pub use crate::actions::data::portal_memberships::PortalMembership;

/// I rapporti da socio di una persona della famiglia, anche finiti, con le quote e gli stati nel
/// tempo. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/memberships", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PortalMembership>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Vec<PortalMembership>>> {
    visible(current.person_id, id).await?;
    let out =
        crate::actions::data::portal_memberships::list(&current.tenant.default_locale, id).await?;
    Ok(Json(out))
}
