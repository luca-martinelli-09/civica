//! API pubblica: le iscrizioni dell'ente, con una chiave che ha `enrollments.read`.

use crate::http::Query;
use axum::http::HeaderMap;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::api_keys::authorize;
use crate::error::{AppError, ErrorBody};
use crate::sql::Fetch as _;
use crate::tenancy::Tenant;

const PAGE: i64 = 100;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiEnrollment {
    pub id: Uuid,
    /// `pending_payment`, `pending_approval`, `waitlisted`, `active`, `trial`, `suspended`,
    /// `withdrawn`, `transferred`, `rejected`…
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: Option<NaiveDate>,
    pub offer_id: Uuid,
    pub offer_code: String,
    pub offer_name: String,
}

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
    // SQL: filtri facoltativi, cursore, nome nella lingua e date chrono del contratto
    let mut data: Vec<ApiEnrollment> = crate::sql::query(
        "select e.id, e.status, e.created_at, p.id as person_id, p.first_name, p.last_name, p.birth_date,
                f.id as offer_id, f.code as offer_code, coalesce(f.name_i18n ->> $6, f.name_i18n ->> 'it') as offer_name
         from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
         where ($1::text is null or e.status = $1) and ($2::uuid is null or e.offer_id = $2)
           and ($3::timestamptz is null or e.created_at >= $3) and ($4::uuid is null or e.id > $4)
           and p.deleted_at is null
         order by e.id limit $5",
    )
    .bind(&q.status)
    .bind(offer_id)
    .bind(created_since)
    .bind(cursor)
    .bind(limit + 1)
    .bind(&tenant.default_locale).all()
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
