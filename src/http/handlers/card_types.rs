//! I tipi di tessera usati con un ente di affiliazione: le scelte del filtro delle tessere.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::data::cards as data;
use crate::auth::CurrentAccount;
use crate::models::CardPolicy;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TypesQuery {
    pub affiliation_body_id: Uuid,
}

/// I tipi di tessera usati con un ente di affiliazione (le scelte del filtro). Permesso `person.read`.
#[utoipa::path(get, path = "/cards/types", tag = "persons", params(TypesQuery), security(("session" = [])),
    responses((status = 200, body = Vec<String>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<TypesQuery>,
) -> laravel::Result<Json<Vec<String>>> {
    current.authorize(CardPolicy::view_any, ()).await?;
    let rows = data::types(q.affiliation_body_id).await?;
    Ok(Json(rows.into_iter().map(|(t,)| t).collect()))
}
