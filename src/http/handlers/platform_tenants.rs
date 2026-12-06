//! Gli enti della piattaforma visti dalla console: elenco e stato.

use crate::http::Query;
use crate::http::Valid;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PlatformTenant {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    /// `active` o `inactive` (sola lettura).
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    pub support_accesses: i64,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TenantQuery {
    /// Cerca nel nome o nell'indirizzo dell'ente.
    #[param(nullable)]
    pub q: Option<String>,
}

/// Gli enti della piattaforma, dai più recenti, al massimo 100.
#[utoipa::path(get, path = "/platform/tenants", tag = "platform", params(TenantQuery),
    responses((status = 200, body = Vec<PlatformTenant>), (status = 401, body = ErrorBody)))]
pub async fn index(
    _operator: Operator,
    Query(q): Query<TenantQuery>,
) -> laravel::Result<Json<Vec<PlatformTenant>>> {
    // SQL: ricerca facoltativa, conteggio da sottoquery, date chrono del contratto
    let rows = crate::sql::query(
        "select t.id, t.slug, t.name, t.status, t.created_at,
                (select count(*) from platform.support_access s where s.tenant_id = t.id) as support_accesses
         from platform.tenant t
         where $1::text is null or t.slug ilike '%' || $1 || '%' or t.name ilike '%' || $1 || '%'
         order by t.created_at desc limit 100",
    )
    .bind(
        q.q.as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(crate::actions::persons::like_escape),
    ).all()
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TenantStatusInput {
    /// `active` o `inactive` (sola lettura).
    pub status: String,
}

/// Attiva o disattiva un ente: disattivo, resta consultabile in sola lettura.
#[utoipa::path(post, path = "/platform/tenants/{tenant}/status", tag = "platform", params(("tenant" = Uuid, Path)),
    request_body = TenantStatusInput, responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn update_status(
    operator: Operator,
    Params(id): Params<Uuid>,
    Valid(s): Valid<TenantStatusInput>,
) -> laravel::Result<NoContent> {
    if !["active", "inactive"].contains(&s.status.as_str()) {
        return Err(AppError::ConsoleInvalid("stato".into()).into());
    }
    let done = db::table("platform.tenant")
        .filter(col("id").eq(id))
        .update(values! { status: &s.status })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    tracing::info!(operator = %operator.id, tenant = %id, status = s.status, "stato dell'ente cambiato");
    Ok(NoContent)
}
