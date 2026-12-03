//! La famiglia di chi accede: sé stesso e i minori di cui è tutore con "può vedere".

use laravel::http::Json;

use crate::actions::portal::{PortalPerson, family};
use crate::auth::CurrentAccount;

/// La famiglia di chi accede. Basta l'accesso.
#[utoipa::path(get, path = "/portal/family", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<PortalPerson>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PortalPerson>>> {
    let people = family(current.person_id).await?;
    Ok(Json(people))
}
