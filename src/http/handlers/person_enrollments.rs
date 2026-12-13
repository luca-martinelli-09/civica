//! Le iscrizioni di una persona, per la sezione Attività della scheda.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::data::person_enrollments::PersonEnrollment;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::EnrollmentPolicy;

/// Le iscrizioni della persona alle offerte, prima quelle in corso, poi le più recenti.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/enrollments", tag = "offers", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<PersonEnrollment>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<PersonEnrollment>>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    let rows =
        crate::actions::data::person_enrollments::list(person.id, &current.tenant.default_locale)
            .await?;
    Ok(Json(rows))
}
