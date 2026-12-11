//! Addebiti e incassi di un'organizzazione (un ente socio, un cliente): come quelli della persona.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;

use crate::actions::charges::{Charge, list};
use crate::actions::payments::PersonPayment;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::person_charges::{ManualCharge, manual};
use crate::models::PaymentPolicy;

/// Addebiti dell'organizzazione con le loro rate. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/charges", tag = "money", params(("organization" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Charge>)))]
pub async fn index(
    current: CurrentAccount,
    organization: crate::models::Organization,
) -> laravel::Result<Json<Vec<Charge>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = list(organization.id, &current.tenant.default_locale).await?;
    Ok(Json(rows))
}

/// Addebito a mano all'organizzazione: una rata sola. Permesso `payment.record`.
#[utoipa::path(post, path = "/organizations/{organization}/charges", tag = "money", params(("organization" = Uuid, Path)),
    request_body = ManualCharge, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved),
              (status = 400, body = ErrorBody, description = "`payment.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: nel cestino")))]
pub async fn store(
    current: CurrentAccount,
    organization: crate::models::Organization,
    Valid(c): Valid<ManualCharge>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    // nel cestino si legge soltanto
    if organization.deleted_at.is_some() {
        return Err(crate::error::AppError::NotFound.into());
    }
    manual(current, None, Some(organization.id), c).await
}

/// Incassi pagati dall'organizzazione o ripartiti sui suoi addebiti. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/payments", tag = "money", params(("organization" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonPayment>)))]
pub async fn payments(
    current: CurrentAccount,
    organization: crate::models::Organization,
) -> laravel::Result<Json<Vec<PersonPayment>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = crate::actions::payments::list(organization.id).await?;
    Ok(Json(rows))
}
