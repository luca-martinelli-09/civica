//! Le informative da leggere per iscriversi a un'offerta dal portale.

use laravel::http::Json;

use crate::actions::portal::offer_notices;
use crate::auth::CurrentAccount;

/// Informative da leggere per iscriversi a un'offerta: privacy e regolamento da accettare, le
/// altre (immagini, comunicazioni) a scelta. Basta l'accesso.
#[utoipa::path(get, path = "/portal/offers/{offer}/notices", tag = "portal", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<crate::actions::consents::Notice>)))]
pub async fn index(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<crate::actions::consents::Notice>>> {
    let offer = offer.id;
    let rows = offer_notices(offer, &current.tenant.default_locale).await?;
    Ok(Json(rows))
}
