//! Le persone della famiglia dal portale: iscrizioni, rate e incassi.

use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::portal::{PortalPerson, family, visible};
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

/// Iscrizioni, rate e incassi di tutta la famiglia, in una risposta. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<PortalDetail>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PortalDetail>>> {
    let mut people = vec![];
    for person in family(current.person_id).await? {
        people.push(detail(person, &current.tenant.default_locale).await?);
    }
    Ok(Json(people))
}

/// Iscrizioni, rate e incassi di una persona della famiglia. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = PortalDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<PortalDetail>> {
    let person = visible(current.person_id, id).await?;
    Ok(Json(detail(person, &current.tenant.default_locale).await?))
}

async fn detail(person: PortalPerson, locale: &str) -> laravel::Result<PortalDetail> {
    Ok(PortalDetail {
        enrollments: crate::actions::data::portal_people::enrollments(person.id, locale).await?,
        charges: crate::actions::charges::list(person.id, locale).await?,
        payments: crate::actions::payments::list(person.id).await?,
        person,
    })
}
