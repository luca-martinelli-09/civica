//! API pubblica: le iscrizioni dell'ente, con una chiave che ha `enrollments.read`.

use crate::http::Query;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::api_keys::authorize;
use crate::actions::data::api_enrollments::ApiEnrollment;
use crate::error::{AppError, ErrorBody};
use crate::tenancy::Tenant;

const PAGE: i64 = 100;

#[derive(Serialize, utoipa::ToSchema)]
pub struct EnrollmentPage {
    pub data: Vec<ApiEnrollment>,
    /// Da passare come `cursor` per la pagina successiva; assente all'ultima.
    pub next_cursor: Option<String>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EnrollmentQuery {
    #[param(nullable)]
    pub status: Option<String>,
    #[param(nullable, value_type = Option<Uuid>)]
    pub offer_id: Option<String>,
    /// Solo le iscrizioni create da questo momento (RFC 3339).
    #[param(nullable, value_type = Option<DateTime<Utc>>)]
    pub created_since: Option<String>,
    /// Righe per pagina, al massimo 100.
    #[param(nullable, value_type = Option<i64>)]
    pub limit: Option<String>,
    #[param(nullable, value_type = Option<Uuid>)]
    pub cursor: Option<String>,
}

// I filtri si leggono come testo e si convertono qui: un valore non valido resta un 400, come per
// un'API pubblica deve essere, invece di sparire come nelle query tolleranti di Laravel.
fn parse<T: std::str::FromStr>(field: &str, value: Option<&str>) -> Result<Option<T>, AppError> {
    value
        .map(|v| {
            v.parse()
                .map_err(|_| AppError::RequestInvalid(field.into()))
        })
        .transpose()
}

/// Le iscrizioni dell'ente, dalla più vecchia. Chiave con `enrollments.read`.
#[utoipa::path(get, path = "/v1/enrollments", tag = "public-api", params(EnrollmentQuery),
    security(("api_key" = [])),
    responses((status = 200, body = EnrollmentPage), (status = 401, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn index(
    tenant: Tenant,
    headers: HeaderMap,
    Query(q): Query<EnrollmentQuery>,
) -> laravel::Result<Json<EnrollmentPage>> {
    let offer_id: Option<Uuid> = parse("offer_id", q.offer_id.as_deref())?;
    let created_since: Option<DateTime<Utc>> = parse("created_since", q.created_since.as_deref())?;
    let limit: Option<i64> = parse("limit", q.limit.as_deref())?;
    let cursor: Option<Uuid> = parse("cursor", q.cursor.as_deref())?;
    authorize(&headers, "enrollments.read").await?;
    let limit = limit.unwrap_or(PAGE).clamp(1, PAGE);
    let mut data = crate::actions::data::api_enrollments::page(
        q.status.as_deref(),
        offer_id,
        created_since,
        cursor,
        limit + 1,
        &tenant.default_locale,
    )
    .await?;
    // una riga in più dice se c'è un'altra pagina
    let next_cursor = (data.len() as i64 > limit).then(|| {
        data.truncate(limit as usize);
        data.last().map(|e| e.id.to_string())
    });
    Ok(Json(EnrollmentPage {
        data,
        next_cursor: next_cursor.flatten(),
    }))
}
