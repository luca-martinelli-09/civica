//! Chi non ha accettato la versione in vigore del codice di condotta.

use crate::http::Query;
use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::safeguarding::{ACCEPTED, REQUIRED, latest_code};
use crate::auth::CurrentAccount;
use crate::models::SafeguardingPolicy;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PendingConduct {
    pub person_id: Uuid,
    pub person_name: String,
    /// `member` e/o `staff`.
    pub reasons: Vec<String>,
    /// L'ultima accettazione, di una versione precedente o scaduta.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_accepted_at: Option<DateTime<Utc>>,
}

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
    // SQL: chi deve accettare (`REQUIRED`, `union all` con `array_agg`) e chi non l'ha fatto
    let rows = crate::sql::query_built(&format!(
        "select r.person_id, p.first_name || ' ' || p.last_name as person_name, r.reasons,
                (select max(a.accepted_at) from conduct_acceptance a join conduct_code c on c.tenant_id = a.tenant_id and c.id = a.conduct_code_id
                 where a.person_id = r.person_id and c.legal_entity_id = $1) as last_accepted_at
         from ({REQUIRED}) r join person p on p.tenant_id = app_tenant() and p.id = r.person_id
         where p.deleted_at is null and not {ACCEPTED}
         order by p.last_name, p.first_name"
    ))
    .bind(q.legal_entity_id)
    .bind(code.id).all()
    .await?;
    Ok(Json(rows))
}
