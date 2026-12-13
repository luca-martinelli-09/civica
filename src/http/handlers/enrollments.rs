//! Tutte le iscrizioni dell'ente, indipendentemente dall'offerta: la vista «Iscritti», e il
//! dettaglio di un'iscrizione. Le query sono in `actions::enrollment_views`.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::enrollment_views::{
    self, EnrollmentDetail, EnrollmentFacets, EnrollmentRow, EnrollmentsQuery,
};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::EnrollmentPolicy;
use crate::pagination::{Page, PageQuery};

/// Iscrizioni di tutte le offerte, per cognome; gli add-on compaiono come iscrizioni a sé.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments", tag = "offers", params(EnrollmentsQuery, PageQuery),
    security(("session" = [])),
    responses((status = 200, body = Page<EnrollmentRow>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EnrollmentsQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<EnrollmentRow>>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    let (rows, total) = enrollment_views::page(&q, &current.tenant.default_locale, &page).await?;
    Ok(Json(page.wrap(rows, total)))
}

/// Un'iscrizione con ciò che la riguarda: offerta, insegnante, scelte, requisiti, kit,
/// sospensioni e addebiti. Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/{enrollment}", tag = "offers", params(("enrollment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = EnrollmentDetail),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    enrollment: crate::models::Enrollment,
) -> laravel::Result<Json<EnrollmentDetail>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    Ok(Json(
        enrollment_views::detail(&current.tenant.default_locale, &enrollment).await?,
    ))
}

/// I valori dei filtri delle iscrizioni: insegnanti, categorie, comuni, opzioni e add-on delle
/// offerte. Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/facets", tag = "offers", security(("session" = [])),
    responses((status = 200, body = EnrollmentFacets),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn facets(current: CurrentAccount) -> laravel::Result<Json<EnrollmentFacets>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    Ok(Json(
        enrollment_views::facets(&current.tenant.default_locale).await?,
    ))
}
