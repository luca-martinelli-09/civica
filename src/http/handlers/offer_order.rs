//! L'ordine delle attività nel portale, sulle pagine pubbliche e nei widget.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::models::OfferPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OfferOrder {
    /// Le attività nell'ordine in cui si mostrano; quelle che mancano tengono il loro posto.
    pub offers: Vec<Uuid>,
}

/// Sceglie l'ordine delle attività nel portale e sulle pagine pubbliche. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offer-order", tag = "offers", request_body = OfferOrder, security(("session" = [])),
    responses((status = 204, description = "Salvato")))]
pub async fn update(
    current: CurrentAccount,
    Valid(order): Valid<OfferOrder>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::manage, ()).await?;
    crate::actions::data::offers::reorder(&order.offers).await?;
    Ok(NoContent)
}
