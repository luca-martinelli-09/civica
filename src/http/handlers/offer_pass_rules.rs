//! La regola del titolo d'ingresso (carnet o abbonamento) che un'offerta vende.

use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params, Request};
use uuid::Uuid;

use crate::actions::passes::PassRule;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, OfferPolicy};

/// La regola del titolo d'ingresso dell'offerta, se ne vende uno. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/pass-rule", tag = "bookings", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Option<PassRule>), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
) -> laravel::Result<Json<Option<PassRule>>> {
    current.authorize(OfferPolicy::view, &offer).await?;
    let rule = models::Offer::find(offer)
        .await?
        .ok_or(AppError::NotFound)?
        .pass_rule;
    Ok(Json(rule.and_then(|r| serde_json::from_value(r).ok())))
}

/// Imposta o toglie (`null`) la regola del titolo dell'offerta. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/pass-rule", tag = "bookings", params(("offer" = Uuid, Path)),
    request_body = Option<PassRule>, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    request: Request,
) -> laravel::Result<NoContent> {
    // il corpo può essere `null`: niente `Valid`
    crate::http::require_json(request.header("content-type"))?;
    let rule: Option<PassRule> = request.json()?;
    if rule
        .as_ref()
        .is_some_and(|r| r.valid_days <= 0 || r.units.is_some_and(|u| u <= 0))
    {
        return Err(AppError::SpaceInvalid("ingressi e giorni di validità".into()).into());
    }
    current.authorize(OfferPolicy::manage, ()).await?;
    current.authorize(OfferPolicy::view, &offer).await?;
    let done = update!(models::Offer::query().filter(models::Offer::id.eq(offer)) {
        pass_rule: rule.map(|r| serde_json::to_value(r).expect("json")),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
