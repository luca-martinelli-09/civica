//! Le occupazioni di uno spazio in un intervallo.

use crate::http::Query;
use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Occupation {
    pub source: String,
    pub source_id: Uuid,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub starts_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub ends_at: DateTime<Utc>,
    /// Lo spazio richiesto: diverso da questo se l'occupazione viene da uno spazio che lo contiene.
    pub origin_space_id: Uuid,
    pub origin_space_name: String,
    /// Il motivo, per le chiusure.
    pub label: Option<String>,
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
    // una sola riga per occupazione: quella della palestra intera c'è su ognuna delle sue metà
    // SQL: `distinct on`, intervalli `tsrange` e nome dai jsonb i18n
    let rows = crate::sql::query(
        "select * from (
           select distinct on (o.source, o.source_id, o.starts_at, o.ends_at) o.source, o.source_id, o.starts_at,
                  o.ends_at, o.origin_space_id,
                  coalesce(s.name_i18n ->> $4, s.name_i18n ->> 'it') as origin_space_name,
                  (select c.reason from space_closure c where o.source = 'closure' and c.id = o.source_id) as label
           from space_occupation o join space s on s.tenant_id = o.tenant_id and s.id = o.origin_space_id
           where o.space_id = any($1)
             and tsrange(o.starts_at, o.ends_at) && tsrange($2::timestamptz at time zone 'UTC', $3::timestamptz at time zone 'UTC')
           order by o.source, o.source_id, o.starts_at, o.ends_at) x
         order by starts_at, origin_space_name",
    )
    .bind(&spaces)
    .bind(to_utc(q.from))
    .bind(to_utc(q.to))
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}
