//! Accessi falliti di tutta la piattaforma, per la console: per ente e per indirizzo, con gli allarmi.

use crate::http::Query;
use laravel::http::Json;
use serde::Serialize;

use crate::actions::data::login_failures::{FailureByIp, FailureByTenant};
use crate::auth::Operator;
use crate::error::ErrorBody;

#[derive(Serialize, utoipa::ToSchema)]
pub struct LoginFailures {
    pub hours: i32,
    pub total: i64,
    pub by_tenant: Vec<FailureByTenant>,
    pub by_ip: Vec<FailureByIp>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FailuresQuery {
    /// Ore indietro, predefinite 24 (al massimo 720).
    pub hours: Option<i32>,
}

/// Accessi falliti di tutta la piattaforma, per ente e per indirizzo, con gli allarmi.
#[utoipa::path(get, path = "/platform/login-failures", tag = "platform", params(FailuresQuery),
    responses((status = 200, body = LoginFailures), (status = 401, body = ErrorBody)))]
pub async fn index(
    _operator: Operator,
    Query(q): Query<FailuresQuery>,
) -> laravel::Result<Json<LoginFailures>> {
    let hours = q.hours.unwrap_or(24).clamp(1, 720);
    let total = crate::actions::data::login_failures::total(hours).await?;
    let by_tenant = crate::actions::data::login_failures::by_tenant(hours).await?;
    let by_ip = crate::actions::data::login_failures::by_ip(hours).await?;
    Ok(Json(LoginFailures {
        hours,
        total,
        by_tenant,
        by_ip,
    }))
}
