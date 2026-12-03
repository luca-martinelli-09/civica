//! La lista delle consegne (e gli incarichi) di una carica.

use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::governance::{Task, tasks_of};
use crate::auth::CurrentAccount;
use crate::models::GovernancePolicy;

/// La lista delle consegne (e gli incarichi) di una carica. Permesso `person.read`.
#[utoipa::path(get, path = "/offices/{office}/tasks", tag = "governance", params(("office" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Task>)))]
pub async fn index(
    current: CurrentAccount,
    Params(office): Params<Uuid>,
) -> laravel::Result<Json<Vec<Task>>> {
    current.authorize(GovernancePolicy::view_any, ()).await?;
    Ok(Json(tasks_of(office).await?))
}
