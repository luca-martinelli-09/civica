//! API pubblica (analisi §19): un'integrazione esterna legge i dati dell'ente con una chiave
//! (`Authorization: Bearer gak_…`) che ha i suoi permessi. Risposte in una busta comune
//! (`data`, `next_cursor`) e paginazione a cursore; la documentazione è quella di `/api/docs`.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode, header};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::permissions::API_KEY_MANAGE;
use crate::tenancy::Tenant;

const SCOPES: &[&str] = &["enrollments.read", "offers.read"];
const PAGE: i64 = 100;

/// Richieste al minuto per chiave.
pub const RATE_PER_MINUTE: i32 = 120;

/// Apre la transazione dell'ente per una chiave valida con il permesso richiesto.
async fn authorize(
    state: &AppState,
    tenant: &Tenant,
    headers: &HeaderMap,
    scope: &str,
) -> Result<Transaction<'static, Postgres>, AppError> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthenticated)?;
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    // la finestra si conta solo per le richieste accettate: oltre il limite la transazione si annulla
    let row: Option<(Vec<String>, i32)> = sqlx::query_as(
        "update api_key set last_used_at = now(),
                window_count = case when window_started_at > now() - interval '1 minute' then window_count + 1 else 1 end,
                window_started_at = case when window_started_at > now() - interval '1 minute' then window_started_at else now() end
         where token_hash = $1 and revoked_at is null returning scopes, window_count",
    )
    .bind(token_hash(token.trim()))
    .fetch_optional(&mut *tx)
    .await?;
    let scopes = match row {
        Some((_, count)) if count > RATE_PER_MINUTE => return Err(AppError::RateLimited),
        other => other.map(|(s, _)| s),
    };
    match scopes {
        None => Err(AppError::Unauthenticated),
        Some(s) if !s.iter().any(|x| x == scope) => {
            Err(AppError::Forbidden(if scope == "offers.read" {
                "offers.read"
            } else {
                "enrollments.read"
            }))
        }
        Some(_) => Ok(tx),
    }
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiEnrollment {
    pub id: Uuid,
    /// `pending_payment`, `pending_approval`, `waitlisted`, `active`, `trial`, `suspended`,
    /// `withdrawn`, `transferred`, `rejected`…
    pub status: String,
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

#[derive(Deserialize, utoipa::IntoParams)]
pub struct EnrollmentQuery {
    pub status: Option<String>,
    pub offer_id: Option<Uuid>,
    /// Solo le iscrizioni create da questo momento (RFC 3339).
    pub created_since: Option<DateTime<Utc>>,
    /// Righe per pagina, al massimo 100.
    pub limit: Option<i64>,
    pub cursor: Option<Uuid>,
}

/// Le iscrizioni dell'ente, dalla più vecchia. Chiave con `enrollments.read`.
#[utoipa::path(get, path = "/v1/enrollments", tag = "public-api", params(EnrollmentQuery),
    security(("api_key" = [])),
    responses((status = 200, body = EnrollmentPage), (status = 401, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn enrollments(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Query(q): Query<EnrollmentQuery>,
) -> Result<Json<EnrollmentPage>, AppError> {
    let mut tx = authorize(&state, &tenant, &headers, "enrollments.read").await?;
    let limit = q.limit.unwrap_or(PAGE).clamp(1, PAGE);
    let mut data: Vec<ApiEnrollment> = sqlx::query_as(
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
    .bind(q.offer_id)
    .bind(q.created_since)
    .bind(q.cursor)
    .bind(limit + 1)
    .bind(&tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiOffer {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub status: String,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OfferList {
    pub data: Vec<ApiOffer>,
}

/// Le attività (offerte) dell'ente. Chiave con `offers.read`.
#[utoipa::path(get, path = "/v1/offers", tag = "public-api", security(("api_key" = [])),
    responses((status = 200, body = OfferList), (status = 401, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn offers(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
) -> Result<Json<OfferList>, AppError> {
    let mut tx = authorize(&state, &tenant, &headers, "offers.read").await?;
    let data = sqlx::query_as(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, status, starts_on, ends_on
         from offer order by starts_on nulls last, code",
    )
    .bind(&tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(OfferList { data }))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiKey {
    pub id: Uuid,
    pub name: String,
    /// L'inizio della chiave, per riconoscerla.
    pub prefix: String,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// Le chiavi dell'API. Permesso `api_key.manage`.
#[utoipa::path(get, path = "/api-keys", tag = "public-api", security(("session" = [])),
    responses((status = 200, body = Vec<ApiKey>)))]
pub async fn keys(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<ApiKey>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, API_KEY_MANAGE).await?;
    let rows = sqlx::query_as(
        "select id, name, prefix, scopes, created_at, last_used_at, revoked_at from api_key
         order by revoked_at is not null, created_at desc",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ApiKeyInput {
    pub name: String,
    /// `enrollments.read`, `offers.read`.
    pub scopes: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CreatedApiKey {
    pub id: Uuid,
    /// La chiave intera: si mostra solo ora.
    pub token: String,
}

/// Una nuova chiave con i suoi permessi. Permesso `api_key.manage`.
#[utoipa::path(post, path = "/api-keys", tag = "public-api", request_body = ApiKeyInput, security(("session" = [])),
    responses((status = 201, body = CreatedApiKey), (status = 400, body = ErrorBody)))]
pub async fn create_key(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(k): Json<ApiKeyInput>,
) -> Result<(StatusCode, Json<CreatedApiKey>), AppError> {
    if k.name.trim().is_empty()
        || k.scopes.is_empty()
        || k.scopes.iter().any(|s| !SCOPES.contains(&s.as_str()))
    {
        return Err(AppError::ApiKeyInvalid("nome e permessi".into()));
    }
    let token = format!("gak_{}", new_token());
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, API_KEY_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into api_key (name, prefix, token_hash, scopes, created_by_account_id) values ($1, $2, $3, $4, $5)
         returning id",
    )
    .bind(k.name.trim())
    .bind(&token[..12])
    .bind(token_hash(&token))
    .bind(&k.scopes)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(CreatedApiKey { id, token })))
}

/// Revoca una chiave: da subito non apre più nulla. Permesso `api_key.manage`.
#[utoipa::path(post, path = "/api-keys/{id}/revoke", tag = "public-api", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn revoke(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, API_KEY_MANAGE).await?;
    let done =
        sqlx::query("update api_key set revoked_at = now() where id = $1 and revoked_at is null")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
