//! Gli add-on di un'offerta.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, Offer, OfferAddon, OfferPolicy};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Addon {
    pub offer_id: Uuid,
    pub name: String,
}

/// Add-on di un'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/addons", tag = "offers", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Addon>)))]
pub async fn index(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<Addon>>> {
    let offer = offer.id;
    current.authorize(OfferPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let addons = OfferAddon::query()
        .filter(OfferAddon::offer_id.eq(offer))
        .select_column(OfferAddon::addon_offer_id);
    let rows = Offer::query()
        .filter(Offer::id.is_in(addons) & Offer::is_kept())
        .order_by(models::name_in(locale))
        .get()
        .await?
        .into_iter()
        .map(|o| Addon {
            offer_id: o.id,
            name: models::localized(&o.name_i18n, locale).unwrap_or_default(),
        })
        .collect();
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AddonsInput {
    pub addon_offer_ids: Vec<Uuid>,
}

/// Sostituisce gli add-on dell'offerta. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/addons", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = AddonsInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`enrollment.addon_invalid`")))]
pub async fn update(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(a): Valid<AddonsInput>,
) -> laravel::Result<NoContent> {
    if a.addon_offer_ids.contains(&offer) {
        return Err(AppError::AddonParentInvalid.into());
    }
    current.authorize(OfferPolicy::manage, ()).await?;
    OfferAddon::query()
        .filter(OfferAddon::offer_id.eq(offer))
        .filter(OfferAddon::addon_offer_id.is_not_in(&a.addon_offer_ids))
        .delete()
        .await?;
    if !a.addon_offer_ids.is_empty() {
        // quelli che ci sono già restano (`on conflict do nothing`)
        let rows: Vec<_> = a
            .addon_offer_ids
            .iter()
            .map(|addon| values! { offer_id: offer, addon_offer_id: *addon })
            .collect();
        db::table("offer_addon")
            .insert_or_ignore(rows)
            .await
            .map_err(|_| AppError::NotFound)?;
    }
    Ok(NoContent)
}
