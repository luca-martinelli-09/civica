//! Webhook in entrata: un link segreto che un dispositivo chiama per fare un'azione nel
//! gestionale, senza accesso e senza firmare nulla (un lettore QR o NFC sa solo chiamare un
//! indirizzo). Il segreto è nel link: se ne salva solo l'hash, si mostra una volta sola e si
//! revoca disattivandolo. L'azione per ora è far passare una prenotazione da una lista
//! d'ingresso: il dispositivo manda il codice letto (`?code=` o nel corpo) e la risposta dice se
//! può entrare, con lo stato HTTP che un lettore sa interpretare (200 entra, 409 già entrata,
//! 404 sconosciuta, 422 non valida qui).

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token};
use crate::error::{AppError, ErrorBody};
use crate::permissions::WEBHOOK_MANAGE;
use crate::tenancy::Tenant;

fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.trim().as_bytes()).to_vec()
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InboundHook {
    pub id: Uuid,
    pub name: String,
    /// `checkin`.
    pub action: String,
    pub checkin_list_id: Option<Uuid>,
    /// Spazio e lista, per mostrarli.
    pub target: Option<String>,
    pub active: bool,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub uses: i32,
}

const HOOKS: &str = "select h.id, h.name, h.action, h.checkin_list_id,
        (select coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') || ' · ' || l.name
         from checkin_list l join space s on s.tenant_id = l.tenant_id and s.id = l.space_id
         where l.id = h.checkin_list_id) as target,
        h.active, h.created_at, h.last_used_at, h.uses
     from inbound_hook h";

/// I webhook in entrata dell'ente. Permesso `webhook.manage`.
#[utoipa::path(get, path = "/inbound-hooks", tag = "webhooks", security(("session" = [])),
    responses((status = 200, body = Vec<InboundHook>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<InboundHook>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, WEBHOOK_MANAGE).await?;
    let rows = sqlx::query_as(&format!("{HOOKS} order by h.created_at desc"))
        .bind(&current.tenant.default_locale)
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct InboundHookInput {
    pub name: String,
    /// `checkin`.
    pub action: String,
    pub checkin_list_id: Option<Uuid>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NewInboundHook {
    pub id: Uuid,
    /// Il link da dare al dispositivo, mostrato una volta sola: dopo resta solo l'hash.
    pub url: String,
}

/// Nuovo webhook in entrata: restituisce il link, una volta sola. Permesso `webhook.manage`.
#[utoipa::path(post, path = "/inbound-hooks", tag = "webhooks", request_body = InboundHookInput,
    security(("session" = [])),
    responses((status = 201, body = NewInboundHook), (status = 400, body = ErrorBody, description = "`webhook.invalid` (con `detail`)")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Json(h): Json<InboundHookInput>,
) -> Result<(StatusCode, Json<NewInboundHook>), AppError> {
    let invalid = |d: &str| AppError::WebhookInvalid(d.into());
    if h.name.trim().is_empty() {
        return Err(invalid("nome"));
    }
    if h.action != "checkin" || h.checkin_list_id.is_none() {
        return Err(invalid("azione: ingresso da una lista"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, WEBHOOK_MANAGE).await?;
    let token = new_token();
    let id: Uuid = sqlx::query_scalar(
        "insert into inbound_hook (name, token_hash, action, checkin_list_id) values ($1, $2, $3, $4) returning id",
    )
    .bind(h.name.trim())
    .bind(hash(&token))
    .bind(&h.action)
    .bind(h.checkin_list_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => invalid("lista sconosciuta"),
        _ => e.into(),
    })?;
    tx.commit().await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    Ok((
        StatusCode::CREATED,
        Json(NewInboundHook {
            id,
            url: format!("{origin}/api/hooks/{token}"),
        }),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct InboundHookActive {
    pub active: bool,
}

/// Attiva o disattiva un webhook in entrata: disattivato, il link non fa più nulla. Permesso
/// `webhook.manage`.
#[utoipa::path(put, path = "/inbound-hooks/{id}", tag = "webhooks", params(("id" = Uuid, Path)),
    request_body = InboundHookActive, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn set_active(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(a): Json<InboundHookActive>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, WEBHOOK_MANAGE).await?;
    let done = sqlx::query("update inbound_hook set active = $2 where id = $1")
        .bind(id)
        .bind(a.active)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Toglie un webhook in entrata. Permesso `webhook.manage`.
#[utoipa::path(delete, path = "/inbound-hooks/{id}", tag = "webhooks", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn remove(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, WEBHOOK_MANAGE).await?;
    let done = sqlx::query("delete from inbound_hook where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::IntoParams, utoipa::ToSchema)]
pub struct HookCall {
    /// Il codice letto dal dispositivo (o il link della prenotazione).
    pub code: Option<String>,
}

/// Lo stato HTTP dell'esito, per i lettori che guardano solo quello.
fn status_of(result: &str) -> StatusCode {
    match result {
        "ok" => StatusCode::OK,
        "already" => StatusCode::CONFLICT,
        "unknown" => StatusCode::NOT_FOUND,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

async fn run(
    state: &AppState,
    tenant: &Tenant,
    token: &str,
    code: Option<String>,
) -> Result<Response, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let (id, list): (Uuid, Option<Uuid>) = sqlx::query_as(
        "select id, checkin_list_id from inbound_hook where token_hash = $1 and active and action = 'checkin'",
    )
    .bind(hash(token))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let code = code
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty())
        .ok_or_else(|| AppError::WebhookInvalid("manca il codice letto".into()))?;
    let list = list.ok_or(AppError::NotFound)?;
    let out = crate::checkin::scan(&mut tx, list, &code, None, None).await?;
    sqlx::query("update inbound_hook set last_used_at = now(), uses = uses + 1 where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((status_of(&out.result), Json(out)).into_response())
}

/// Il dispositivo chiama il link col codice letto: `GET /api/hooks/<segreto>?code=…`. Senza
/// accesso: il segreto è il link.
#[utoipa::path(get, path = "/hooks/{token}", tag = "public", params(("token" = String, Path), HookCall),
    responses((status = 200, body = crate::checkin::ScanResult, description = "Può entrare"),
              (status = 409, body = crate::checkin::ScanResult, description = "Già entrata"),
              (status = 404, description = "Codice o link sconosciuto"),
              (status = 422, body = crate::checkin::ScanResult, description = "Non valida qui o oggi")))]
pub async fn call_get(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(token): Path<String>,
    Query(q): Query<HookCall>,
) -> Result<Response, AppError> {
    run(&state, &tenant, &token, q.code).await
}

/// Come la chiamata `GET`, col codice nel corpo: JSON `{"code": "…"}` o il testo letto così com'è.
#[utoipa::path(post, path = "/hooks/{token}", tag = "public", params(("token" = String, Path), HookCall),
    request_body(content = String, description = "JSON `{\"code\": \"…\"}` o il codice come testo"),
    responses((status = 200, body = crate::checkin::ScanResult), (status = 409, body = crate::checkin::ScanResult),
              (status = 404, description = "Codice o link sconosciuto"), (status = 422, body = crate::checkin::ScanResult)))]
pub async fn call_post(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(token): Path<String>,
    Query(q): Query<HookCall>,
    body: String,
) -> Result<Response, AppError> {
    let code = q.code.or_else(|| {
        serde_json::from_str::<HookCall>(&body)
            .ok()
            .and_then(|c| c.code)
            .or_else(|| Some(body.trim().to_owned()))
    });
    run(&state, &tenant, &token, code).await
}
