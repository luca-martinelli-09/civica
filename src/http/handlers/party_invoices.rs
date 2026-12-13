//! Fatture emesse a un soggetto, persona o organizzazione.

use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::invoices::Invoice;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};

/// Fatture emesse a una persona o a un'organizzazione e le loro note di credito elettroniche, dalle
/// più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/parties/{party}/invoices", tag = "money", params(("party" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Invoice>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(party): Params<Uuid>,
) -> laravel::Result<Json<Vec<Invoice>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    models::Party::find(party)
        .await?
        .ok_or(AppError::NotFound)?;
    let rows = crate::actions::data::party_invoices::list(party).await?;
    Ok(Json(rows))
}
