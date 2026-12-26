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
        people.push(detail(&current, person).await?);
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
    Ok(Json(detail(&current, person).await?))
}

async fn detail(current: &CurrentAccount, person: PortalPerson) -> laravel::Result<PortalDetail> {
    let locale = &current.tenant.default_locale;
    let family: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let mut payments = crate::actions::payments::list(person.id).await?;
    let mine = crate::actions::data::portal_people::installments(&family).await?;
    for p in &mut payments {
        // le note e i motivi sono della segreteria
        p.note = None;
        p.void_reason = None;
        // pagato da altri: solo la parte che riguarda la famiglia
        if !p.payer_party_id.is_some_and(|id| family.contains(&id)) {
            p.allocations.0.retain(|a| mine.contains(&a.installment_id));
            p.amount_cents = p.allocations.0.iter().map(|a| a.amount_cents).sum();
            p.available_cents = 0;
            p.reversed_cents = 0;
            p.payer_name = None;
            p.payer_party_id = None;
        }
    }
    Ok(PortalDetail {
        enrollments: crate::actions::data::portal_people::enrollments(person.id, locale).await?,
        charges: crate::actions::charges::list(person.id, locale).await?,
        payments,
        person,
    })
}
