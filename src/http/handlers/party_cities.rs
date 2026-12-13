//! I comuni di residenza delle persone, per il filtro dell'anagrafica.

use laravel::http::Json;
use laravel::prelude::Authorizable;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PersonPolicy;

/// I comuni di residenza delle persone, per il filtro dell'anagrafica: quelli scritti, senza
/// badare alle maiuscole, dal più frequente. Permesso `person.read`.
#[utoipa::path(get, path = "/parties/cities", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<String>),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<String>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let rows = crate::actions::data::parties::cities().await?;
    Ok(Json(rows.into_iter().map(|(c,)| c).collect()))
}
