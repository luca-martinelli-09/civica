//! Gli incassi di un'organizzazione: pagati da lei o ripartiti sui suoi addebiti.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::payments::PersonPayment;
use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

/// Incassi pagati dall'organizzazione o ripartiti sui suoi addebiti. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/payments", tag = "money", params(("organization" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonPayment>)))]
pub async fn index(
    current: CurrentAccount,
    organization: crate::models::Organization,
) -> laravel::Result<Json<Vec<PersonPayment>>> {
    current.authorize(PaymentPolicy::view_whole, ()).await?;
    let rows = crate::actions::payments::list(organization.id).await?;
    Ok(Json(rows))
}
