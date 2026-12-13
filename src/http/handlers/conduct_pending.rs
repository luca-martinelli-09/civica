//! Chi non ha accettato la versione in vigore del codice di condotta.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::data::conduct_pending as data;
use crate::actions::data::conduct_pending::PendingConduct;
use crate::actions::safeguarding::latest_code;
use crate::auth::CurrentAccount;
use crate::models::SafeguardingPolicy;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PendingQuery {
    pub legal_entity_id: Uuid,
}

/// Chi non ha accettato la versione in vigore del codice. Permesso `safeguarding.manage`.
#[utoipa::path(get, path = "/conduct-pending", tag = "safeguarding", params(PendingQuery),
    security(("session" = [])), responses((status = 200, body = Vec<PendingConduct>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<PendingQuery>,
) -> laravel::Result<Json<Vec<PendingConduct>>> {
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    let Some(code) = latest_code(q.legal_entity_id).await? else {
        return Ok(Json(vec![]));
    };
    let rows = data::pending(q.legal_entity_id, code.id).await?;
    Ok(Json(rows))
}
