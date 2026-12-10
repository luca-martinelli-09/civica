//! Preventivi a un soggetto, persona o organizzazione.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::estimates::{ESTIMATES, Estimate};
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
    // SQL: come l'elenco dei preventivi, per soggetto
    let rows = crate::sql::query_built(&format!(
        "{ESTIMATES} where x.party_id = $1 order by x.issued_on desc, x.number desc"
    ))
    .bind(party)
    .all()
    .await?;
    Ok(Json(rows))
}
