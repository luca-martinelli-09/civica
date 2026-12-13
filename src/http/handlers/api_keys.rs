//! Le chiavi dell'API, coi loro livelli per area. Permesso `api_key.manage`; una chiave con
//! un'area in scrittura solo da un amministratore (`role.manage`) e con una scadenza entro un anno.

use std::collections::BTreeMap;

use crate::http::Valid;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::api_keys::{key_levels, valid_ip};
use crate::actions::oauth::{AREAS, Level, level_map, levels};
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::permissions::{API_KEY_MANAGE, ROLE_MANAGE};
use crate::sql::Fetch as _;
use crate::support::time::to_utc;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiKey {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// L'inizio della chiave, per riconoscerla.
    pub prefix: String,
    /// Il livello in ogni area (`actions::oauth::AREAS`).
    #[sqlx(json)]
    pub levels: BTreeMap<String, Level>,
    /// I permessi di `/v1` delle chiavi di prima dei livelli: valgono Lettura in `activities`.
    #[sqlx(json)]
    #[serde(skip)]
    pub scopes: Vec<String>,
    /// Chi l'ha creata: la chiave agisce come il suo account.
    pub created_by: Option<String>,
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

#[derive(Serialize, utoipa::ToSchema)]
pub struct ApiKeys {
    pub keys: Vec<ApiKey>,
    /// Chi guarda può creare chiavi con aree in scrittura (`role.manage`).
    pub can_write: bool,
}

/// Le chiavi dell'API. Permesso `api_key.manage`.
#[utoipa::path(get, path = "/api-keys", tag = "public-api", security(("session" = [])),
    responses((status = 200, body = ApiKeys)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<ApiKeys>> {
    current.require(API_KEY_MANAGE).await?;
    // SQL: il query builder non legge il jsonb in un `Vec`
    let rows: Vec<ApiKey> = crate::sql::query(
        "select k.id, k.name, k.description, k.prefix, k.levels, k.scopes, k.allowed_ips, k.expires_at,
                k.created_at, k.last_used_at, k.revoked_at,
                coalesce(pe.first_name || ' ' || pe.last_name, a.email) as created_by
         from api_key k
         left join account a on a.tenant_id = k.tenant_id and a.id = k.created_by_account_id
         left join person pe on pe.tenant_id = a.tenant_id and pe.id = a.person_id
         order by k.revoked_at is not null, k.created_at desc",
    )
    .all()
    .await?;
    let keys = rows
        .into_iter()
        .map(|k| ApiKey {
            levels: level_map(&key_levels(&k.levels, &k.scopes)),
            ..k
        })
        .collect();
    let can_write = crate::permissions::has(current.id, ROLE_MANAGE).await?;
    Ok(Json(ApiKeys { keys, can_write }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ApiKeyInput {
    pub name: String,
    pub description: Option<String>,
    /// Il livello in ogni area (`registry`, `membership`, `activities`, `bookings`, `accounting`,
    /// `documents`, `exports`, `settings`); un'area assente è `none`. `/v1` vuole la lettura in
    /// `activities`. Un'area in scrittura solo con `role.manage`.
    #[schema(value_type = BTreeMap<String, Level>)]
    pub levels: BTreeMap<String, String>,
    /// Dopo questo istante la chiave non vale più; assente = non scade. Obbligatoria, entro un
    /// anno, se un'area è in scrittura.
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

/// Una nuova chiave coi suoi livelli per area: agisce come chi la crea, mai oltre i suoi permessi.
/// Permesso `api_key.manage`; con un'area in scrittura anche `role.manage` e una scadenza entro un
/// anno.
#[utoipa::path(post, path = "/api-keys", tag = "public-api", request_body = ApiKeyInput, security(("session" = [])),
    responses((status = 201, body = CreatedApiKey), (status = 400, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(k): Valid<ApiKeyInput>,
) -> laravel::Result<Created<CreatedApiKey>> {
    // un livello che non c'è è un 400 come gli altri
    let Ok(map) = serde_json::from_value::<BTreeMap<String, Level>>(serde_json::json!(k.levels))
    else {
        return Err(AppError::ApiKeyInvalid("livelli".into()).into());
    };
    let given = levels(&map);
    if k.name.trim().is_empty()
        || map.keys().any(|a| !AREAS.iter().any(|(area, _)| area == a))
        || given.iter().all(|l| *l == Level::None)
    {
        return Err(AppError::ApiKeyInvalid("nome e permessi".into()).into());
    }
    let writes = given.contains(&Level::Write);
    let expires_at = k.expires_at.map(to_utc);
    // in scrittura la chiave scade per forza, entro un anno (un giorno in più per la fine del
    // giorno scelto nell'ora di chi la crea)
    let latest = crate::support::time::now_utc() + chrono::Duration::days(366);
    if expires_at.is_some_and(|at| at <= crate::support::time::now_utc())
        || (writes && expires_at.is_none_or(|at| at > latest))
    {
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
    if writes {
        current.require(ROLE_MANAGE).await?;
    }
    // SQL: i livelli sono un jsonb, che il query builder non lega
    let id = crate::sql::query(
        "insert into api_key (name, description, prefix, token_hash, scopes, levels, expires_at,
                              allowed_ips, created_by_account_id)
         values ($1, nullif(trim($2), ''), $3, $4, '[]', $5, $6, $7, $8)
         returning id",
    )
    .bind(k.name.trim())
    .bind(k.description.as_deref())
    .bind(&token[..12])
    .bind(token_hash(&token))
    .bind(serde_json::json!(level_map(&given)))
    .bind(expires_at.map(|at| at.naive_utc()))
    .bind(serde_json::json!(ips))
    .bind(current.id)
    .scalar_one()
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
