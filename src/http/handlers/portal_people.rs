//! Una persona della famiglia dal portale: iscrizioni, rate e incassi.

use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::portal::{PortalPerson, visible};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

pub use crate::actions::data::portal_people::PortalEnrollment;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalDetail {
    pub person: PortalPerson,
    pub enrollments: Vec<PortalEnrollment>,
    pub charges: Vec<crate::actions::charges::Charge>,
    pub payments: Vec<crate::actions::payments::PersonPayment>,
}

/// Iscrizioni, rate e incassi di una persona della famiglia. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = PortalDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<PortalDetail>> {
    let locale = &current.tenant.default_locale;
    let person = visible(current.person_id, id).await?;
    let enrollments = crate::actions::data::portal_people::enrollments(id, locale).await?;
    let charges = crate::actions::charges::list(id, locale).await?;
    let payments = crate::actions::payments::list(id).await?;
    Ok(Json(PortalDetail {
        person,
        enrollments,
        charges,
        payments,
    }))
}
