//! Comuni per l'autocompletamento del luogo di nascita.

use crate::http::Query;
use laravel::http::Json;

use crate::actions::places::search;
use crate::auth::CurrentAccount;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PlaceQuery {
    pub q: String,
}

/// Comuni per l'autocompletamento del luogo di nascita (`Nome (SIGLA)`).
#[utoipa::path(get, path = "/places", tag = "persons", params(PlaceQuery), security(("session" = [])),
    responses((status = 200, body = Vec<String>)))]
pub async fn index(
    _current: CurrentAccount,
    Query(q): Query<PlaceQuery>,
) -> laravel::Result<Json<Vec<String>>> {
    Ok(Json(search(&q.q, 10)))
}
