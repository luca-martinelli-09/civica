//! Il listino di un'offerta.

use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params, Request};
use uuid::Uuid;

use crate::actions::prices::{OfferPrice, prices_of, save_prices};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PricePolicy;

/// Listino dell'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/prices", tag = "money", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<OfferPrice>)))]
pub async fn index(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<OfferPrice>>> {
    let offer = offer.id;
    current.authorize(PricePolicy::view_any, ()).await?;
    let rows = prices_of(&current.tenant.default_locale, offer).await?;
    Ok(Json(rows))
}

/// Sostituisce il listino dell'offerta. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/prices", tag = "money", params(("offer" = Uuid, Path)),
    request_body = Vec<OfferPrice>, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`price.in_use`: voce già addebitata")))]
pub async fn update(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    request: Request,
) -> laravel::Result<NoContent> {
    // il corpo è un elenco: niente `Valid`
    crate::http::require_json(request.header("content-type"))?;
    let prices: Vec<OfferPrice> = request.json()?;
    current.authorize(PricePolicy::manage, ()).await?;
    save_prices(&current.tenant.default_locale, offer, &prices).await?;
    Ok(NoContent)
}
