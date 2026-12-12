//! Le chiavi dell'API pubblica, coi loro permessi. Permesso `api_key.manage`.

use crate::http::Valid;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::api_keys::{SCOPES, valid_ip};
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::permissions::API_KEY_MANAGE;
use crate::sql::Fetch as _;
use crate::support::time::to_utc;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiKey {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// L'inizio della chiave, per riconoscerla.
    pub prefix: String,
    #[sqlx(json)]
    pub scopes: Vec<String>,
    /// Indirizzi IP o reti CIDR da cui la chiave vale; vuoto = da ovunque.
    #[sqlx(json)]
    pub allowed_ips: Vec<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub expires_at: Option<DateTime<Utc>>,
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
        "select id, name, description, prefix, scopes, allowed_ips, expires_at, created_at, last_used_at,
                revoked_at
         from api_key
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
    pub description: Option<String>,
    /// `enrollments.read`, `offers.read`.
    pub scopes: Vec<String>,
    /// Dopo questo istante la chiave non vale più; assente = non scade.
    #[schema(value_type = Option<DateTime<Utc>>)]
    pub expires_at: Option<laravel::time::Timestamp>,
    /// Indirizzi IP (`203.0.113.7`) o reti CIDR (`203.0.113.0/24`) ammessi; vuoto = da ovunque.
    #[serde(default)]
    pub allowed_ips: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CreatedApiKey {
    pub id: Uuid,
    /// La chiave intera: si mostra solo ora, poi resta solo il suo hash.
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
    let expires_at = k.expires_at.map(to_utc);
    if expires_at.is_some_and(|at| at <= Utc::now()) {
        return Err(AppError::ApiKeyInvalid("scadenza".into()).into());
    }
    let ips: Vec<&str> = k
        .allowed_ips
        .iter()
        .map(|ip| ip.trim())
        .filter(|ip| !ip.is_empty())
        .collect();
    if let Some(bad) = ips.iter().find(|ip| !valid_ip(ip)) {
        return Err(AppError::ApiKeyInvalid(format!("indirizzo {bad}")).into());
    }
    let token = format!("gak_{}", new_token());
    current.require(API_KEY_MANAGE).await?;
    // SQL: gli `scopes` sono un jsonb, che il query builder non lega
    let id = crate::sql::query(
        "insert into api_key (name, description, prefix, token_hash, scopes, expires_at, allowed_ips,
                              created_by_account_id)
         values ($1, nullif(trim($2), ''), $3, $4, $5, $6, $7, $8)
         returning id",
    )
    .bind(k.name.trim())
    .bind(k.description.as_deref())
    .bind(&token[..12])
    .bind(token_hash(&token))
    .bind(serde_json::json!(k.scopes))
    .bind(expires_at.map(|at| at.naive_utc()))
    .bind(serde_json::json!(ips))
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
