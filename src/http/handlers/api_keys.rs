//! Le chiavi dell'API pubblica, coi loro permessi. Permesso `api_key.manage`.

use crate::http::Valid;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::api_keys::SCOPES;
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::permissions::API_KEY_MANAGE;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiKey {
    pub id: Uuid,
    pub name: String,
    /// L'inizio della chiave, per riconoscerla.
    pub prefix: String,
    #[sqlx(json)]
    pub scopes: Vec<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_used_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub revoked_at: Option<DateTime<Utc>>,
}

/// Le chiavi dell'API. Permesso `api_key.manage`.
#[utoipa::path(get, path = "/api-keys", tag = "public-api", security(("session" = [])),
    responses((status = 200, body = Vec<ApiKey>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ApiKey>>> {
    current.require(API_KEY_MANAGE).await?;
    // SQL: il query builder non legge il jsonb in un `Vec`
    let rows = crate::sql::query(
        "select id, name, prefix, scopes, created_at, last_used_at, revoked_at from api_key
         order by revoked_at is not null, created_at desc",
    )
    .all()
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
pub async fn store(
    current: CurrentAccount,
    Valid(k): Valid<ApiKeyInput>,
) -> laravel::Result<Created<CreatedApiKey>> {
    if k.name.trim().is_empty()
        || k.scopes.is_empty()
        || k.scopes.iter().any(|s| !SCOPES.contains(&s.as_str()))
    {
        return Err(AppError::ApiKeyInvalid("nome e permessi".into()).into());
    }
    let token = format!("gak_{}", new_token());
    current.require(API_KEY_MANAGE).await?;
    // SQL: gli `scopes` sono un jsonb, che il query builder non lega
    let id = crate::sql::query(
        "insert into api_key (name, prefix, token_hash, scopes, created_by_account_id) values ($1, $2, $3, $4, $5)
         returning id",
    )
    .bind(k.name.trim())
    .bind(&token[..12])
    .bind(token_hash(&token))
    .bind(serde_json::json!(k.scopes))
    .bind(current.id).scalar_one()
    .await?;
    Ok(Created(CreatedApiKey { id, token }))
}

/// Revoca una chiave: da subito non apre più nulla. Permesso `api_key.manage`.
#[utoipa::path(post, path = "/api-keys/{api_key}/revoke", tag = "public-api", params(("api_key" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn revoke(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(API_KEY_MANAGE).await?;
    let done = db::table("api_key")
        .filter(col("id").eq(id) & col("revoked_at").is_null())
        .update(values! { revoked_at: db::raw!("now()") })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
