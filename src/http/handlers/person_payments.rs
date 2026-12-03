//! Incassi che riguardano la persona.

use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::payments::{PersonPayment, list};
use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

/// Incassi che riguardano la persona: pagati da lei o ripartiti sulle sue rate. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/payments", tag = "money", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonPayment>)))]
pub async fn index(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
) -> laravel::Result<Json<Vec<PersonPayment>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = list(person).await?;
    Ok(Json(rows))
}
