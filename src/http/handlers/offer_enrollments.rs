//! Iscrizioni di un'offerta: l'elenco e l'iscrizione allo sportello.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::data::offer_enrollments::Enrollment;
use crate::actions::enrollments::{EnrollInput, EnrollOutcome, enroll};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::EnrollmentPolicy;

/// Iscrive una persona allo sportello. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/offers/{offer}/enrollments", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = EnrollInput, security(("session" = [])),
    responses((status = 201, body = EnrollOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.choices_invalid` (con `detail`), `enrollment.requirement_failed` (con `detail`), `enrollment.window_closed`"),
              (status = 409, body = ErrorBody, description = "`enrollment.already_enrolled`, `offer.full`, `offer.closed`")))]
pub async fn store(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(input): Valid<EnrollInput>,
) -> laravel::Result<Created<EnrollOutcome>> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let outcome = enroll(&current, offer, &input).await?;
    Ok(Created(outcome))
}

/// Iscrizioni di un'offerta: prima chi ha il posto, poi la lista d'attesa in ordine.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/enrollments", tag = "offers", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Enrollment>)))]
pub async fn index(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<Enrollment>>> {
    let offer = offer.id;
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    let rows = crate::actions::data::offer_enrollments::list(offer, &current.tenant.default_locale)
        .await?;
    Ok(Json(rows))
}
