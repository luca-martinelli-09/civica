//! Richieste di un bene dal portale, viste dalla segreteria: le richieste aperte, da segnare come
//! evase (dopo aver fatto la consegna) o rifiutate, con una nota che la famiglia legge nel portale.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::models::InventoryPolicy;

pub use crate::actions::data::loan_requests::LoanRequest;

/// Le richieste aperte, dalle più vecchie. Permesso `person.read`.
#[utoipa::path(get, path = "/loan-requests", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<LoanRequest>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<LoanRequest>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let rows = crate::actions::data::loan_requests::open(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}
