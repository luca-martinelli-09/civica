//! Gli iscritti in corso a cui manca ancora qualcosa del kit dell'offerta.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::data::offer_loan_kits::KitPending;
use crate::auth::CurrentAccount;
use crate::models::OfferPolicy;

/// Gli iscritti in corso a cui manca qualcosa del kit. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/loan-kit/pending", tag = "inventory", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<KitPending>)))]
pub async fn index(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<KitPending>>> {
    let offer = offer.id;
    current.authorize(OfferPolicy::view_any, ()).await?;
    let rows =
        crate::actions::data::offer_loan_kits::pending(offer, &current.tenant.default_locale)
            .await?;
    Ok(Json(rows))
}
