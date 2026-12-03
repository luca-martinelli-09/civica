//! Le offerte a cui ci si iscrive online oggi, dal portale.

use laravel::http::Json;

use crate::actions::portal::{PortalOffer, open_offers};
use crate::auth::CurrentAccount;

/// Offerte a cui ci si iscrive online oggi: pubblicate e con una finestra aperta (o senza
/// finestre). Basta l'accesso.
#[utoipa::path(get, path = "/portal/offers", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<PortalOffer>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PortalOffer>>> {
    let out = open_offers(&current.tenant.default_locale).await?;
    Ok(Json(out))
}
