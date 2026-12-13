//! I valori dei filtri delle iscrizioni: insegnanti, categorie, comuni, opzioni e add-on.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::enrollment_views::{self, EnrollmentFacets};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::EnrollmentPolicy;

/// I valori dei filtri delle iscrizioni: insegnanti, categorie, comuni, opzioni e add-on delle
/// offerte. Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/facets", tag = "offers", security(("session" = [])),
    responses((status = 200, body = EnrollmentFacets),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<EnrollmentFacets>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    Ok(Json(
        enrollment_views::facets(&current.tenant.default_locale).await?,
    ))
}
