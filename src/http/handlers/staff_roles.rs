//! I ruoli dello staff (elenco `staff_roles`, creato alla prima occorrenza).

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::data::staff_roles::StaffRole;
use crate::auth::CurrentAccount;
use crate::models::StaffPolicy;

/// I ruoli dello staff (elenco `staff_roles`, creato alla prima occorrenza). Permesso
/// `person.read`.
#[utoipa::path(get, path = "/staff-roles", tag = "staff", security(("session" = [])),
    responses((status = 200, body = Vec<StaffRole>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<StaffRole>>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    let rows = crate::actions::data::staff_roles::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}
