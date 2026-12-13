//! Gli incarichi di chi accede, con la presa visione della lettera d'incarico.

use laravel::http::Json;

use crate::actions::staff::Engagement;
use crate::auth::CurrentAccount;

/// Gli incarichi di chi accede, con la lettera da leggere. Basta l'accesso.
#[utoipa::path(get, path = "/portal/engagements", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Engagement>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Engagement>>> {
    let rows = crate::actions::data::portal_engagements::current_of(
        &current.tenant.default_locale,
        current.person_id,
    )
    .await?;
    Ok(Json(rows))
}
