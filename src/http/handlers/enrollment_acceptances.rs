//! Conferma del posto offerto dalla lista d'attesa, o posto assegnato a mano a chi è in lista: la
//! segreteria conferma per chi aspetta.

use laravel::http::Json;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::enrollments::{fits_enrollment, settle};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Enrollment, EnrollmentPolicy, Offer};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Accepted {
    /// Stato dell'iscrizione dopo la conferma (firme e approvazione possono ancora mancare).
    pub status: String,
}

/// Conferma il posto offerto, o assegna a mano il posto a chi è in lista d'attesa se c'è posto.
/// Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{enrollment}/acceptance", tag = "offers", params(("enrollment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Accepted),
              (status = 409, body = ErrorBody, description = "`offer.full`: posto non più disponibile"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Accepted>> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let mut enrollment = Enrollment::query()
        .filter(Enrollment::id.eq(id))
        .filter(Enrollment::status.is_in(["place_offered", "waitlisted"]))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let offer = enrollment.offer_id;
    let capacity = Offer::query()
        .filter(Offer::id.eq(offer))
        .lock_for_update()
        .first_or_fail()
        .await?
        .capacity;
    let ok = match enrollment.status.as_str() {
        "place_offered" => enrollment
            .place_offered_until
            .is_some_and(|until| until > laravel::now().timestamp()),
        _ => fits_enrollment(offer, capacity, id).await?,
    };
    if !ok {
        return Err(AppError::OfferFull.into());
    }
    update!(enrollment {
        place_offered_until: None,
    })
    .await?;
    let status = settle(&current, id).await?;
    Ok(Json(Accepted { status }))
}
