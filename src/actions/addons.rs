//! Add-on (analisi §18.1): offerte che si comprano solo insieme a un'iscrizione a un'altra
//! offerta, dalla stessa persona. Ritirare l'iscrizione principale propone il ritiro degli add-on.

use uuid::Uuid;

use crate::error::AppError;
use crate::models::{Enrollment, OfferAddon};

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
