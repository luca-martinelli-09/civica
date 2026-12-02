//! Add-on (analisi §18.1): offerte che si comprano solo insieme a un'iscrizione a un'altra
//! offerta, dalla stessa persona. Ritirare l'iscrizione principale propone il ritiro degli add-on.

use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use laravel::auth::Authorizable as _;
use laravel::db::{self, values};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, Enrollment, Offer, OfferAddon, OfferPolicy};

/// Controlla l'iscrizione principale di un add-on: serve se l'offerta è un add-on, ed è
/// un'iscrizione viva della stessa persona a un'offerta che ha questo add-on.
pub(crate) async fn check_parent(
    offer: Uuid,
    person: Uuid,
    parent: Option<Uuid>,
) -> Result<(), AppError> {
    let is_addon = OfferAddon::query()
        .filter(OfferAddon::addon_offer_id.eq(offer))
        .exists()
        .await?;
    let Some(parent) = parent else {
        return if is_addon {
            Err(AppError::AddonParentRequired)
        } else {
            Ok(())
        };
    };
    // un'offerta che ha questo add-on
    let with_addon = OfferAddon::query()
        .filter(OfferAddon::addon_offer_id.eq(offer))
        .select_column(OfferAddon::offer_id);
    let ok = Enrollment::query()
        .filter(Enrollment::id.eq(parent) & Enrollment::person_id.eq(person))
        .filter(Enrollment::offer_id.is_in(with_addon) & Enrollment::is_open())
        .exists()
        .await?;
    if ok {
        Ok(())
    } else {
        Err(AppError::AddonParentInvalid)
    }
}

/// Iscrizioni vive agli add-on di un'iscrizione: da proporre al ritiro della principale.
pub(crate) async fn children(parent: Uuid) -> Result<Vec<Uuid>, AppError> {
    Ok(Enrollment::query()
        .filter(Enrollment::parent_enrollment_id.eq(parent) & Enrollment::is_open())
        .order_by(Enrollment::created_at)
        .pluck(Enrollment::id)
        .await?)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Addon {
    pub offer_id: Uuid,
    pub name: String,
}

/// Add-on di un'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/addons", tag = "offers", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Addon>)))]
pub async fn list(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<Addon>>, AppError> {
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AddonsInput {
    pub addon_offer_ids: Vec<Uuid>,
}

/// Sostituisce gli add-on dell'offerta. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/addons", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = AddonsInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`enrollment.addon_invalid`")))]
pub async fn put(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(a): Json<AddonsInput>,
) -> Result<StatusCode, AppError> {
    if a.addon_offer_ids.contains(&offer) {
        return Err(AppError::AddonParentInvalid);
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
    Ok(StatusCode::NO_CONTENT)
}
