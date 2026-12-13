//! Preventivi a un soggetto, persona o organizzazione.

use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::estimates::Estimate;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};

/// Preventivi a una persona o a un'organizzazione, dai più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/parties/{party}/estimates", tag = "money", params(("party" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Estimate>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(party): Params<Uuid>,
) -> laravel::Result<Json<Vec<Estimate>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    models::Party::find(party)
        .await?
        .ok_or(AppError::NotFound)?;
    let rows = crate::actions::data::party_estimates::list(party).await?;
    Ok(Json(rows))
}
