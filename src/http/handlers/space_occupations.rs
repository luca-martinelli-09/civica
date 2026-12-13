//! Le occupazioni di uno spazio in un intervallo.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::data::space_occupations as data;
use crate::actions::data::space_occupations::Occupation;
use crate::actions::spaces::within;
use crate::auth::CurrentAccount;
use crate::models::SpacePolicy;
use crate::support::time::to_utc;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WindowQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
}

/// Occupazioni di uno spazio in un intervallo, comprese quelle dello spazio che lo contiene e
/// delle sue parti. Permesso `person.read`.
#[utoipa::path(get, path = "/spaces/{space}/occupations", tag = "structure", params(("space" = Uuid, Path), WindowQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Occupation>)))]
pub async fn index(
    current: CurrentAccount,
    space: crate::models::Space,
    Query(q): Query<WindowQuery>,
) -> laravel::Result<Json<Vec<Occupation>>> {
    let space = space.id;
    current.authorize(SpacePolicy::view_any, ()).await?;
    let spaces = within(space).await?;
    let rows = data::list(
        &spaces,
        to_utc(q.from),
        to_utc(q.to),
        &current.tenant.default_locale,
    )
    .await?;
    Ok(Json(rows))
}
