//! Webhook in entrata: un link segreto che un dispositivo chiama per fare un'azione nel
//! gestionale, senza accesso e senza firmare nulla (un lettore QR o NFC sa solo chiamare un
//! indirizzo). Il segreto è nel link: se ne salva solo l'hash, si mostra una volta sola e si
//! revoca disattivandolo. La chiamata del dispositivo è in `inbound_hook_calls`.

use crate::http::Valid;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use laravel::db::{self, col};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Inject, Params};
use laravel::time::Timestamp;
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token};
use crate::error::{AppError, ErrorBody};
use crate::models::{self, InboundHookPolicy};
use crate::support::time::to_utc;

pub(crate) fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.trim().as_bytes()).to_vec()
}

#[derive(Serialize, utoipa::ToSchema)]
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

/// I webhook in entrata dell'ente. Permesso `webhook.manage`.
#[utoipa::path(get, path = "/inbound-hooks", tag = "webhooks", security(("session" = [])),
    responses((status = 200, body = Vec<InboundHook>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<InboundHook>>> {
    current.authorize(InboundHookPolicy::manage, ()).await?;
    #[derive(db::FromRow)]
    struct Row {
        id: Uuid,
        name: String,
        action: String,
        checkin_list_id: Option<Uuid>,
        target: Option<String>,
        active: bool,
        created_at: Timestamp,
        last_used_at: Option<Timestamp>,
        uses: i32,
    }
    let locale = &current.tenant.default_locale;
    let rows: Vec<Row> = db::table("inbound_hook as h")
        .left_join(
            "checkin_list as l",
            col("l.id").eq(col("h.checkin_list_id")),
        )
        .left_join(
            "space as s",
            col("s.tenant_id").eq(col("l.tenant_id")) & col("s.id").eq(col("l.space_id")),
        )
        .select(["h.id", "h.name", "h.action", "h.checkin_list_id"])
        .add_select([db::raw!(
            "coalesce(s.name_i18n ->> {locale}, s.name_i18n ->> 'it') || ' · ' || l.name"
        )
        .alias("target")])
        .add_select(["h.active", "h.created_at", "h.last_used_at", "h.uses"])
        .order_by(col("h.created_at").desc())
        .get()
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| InboundHook {
                id: r.id,
                name: r.name,
                action: r.action,
                checkin_list_id: r.checkin_list_id,
                target: r.target,
                active: r.active,
                created_at: to_utc(r.created_at),
                last_used_at: r.last_used_at.map(to_utc),
                uses: r.uses,
            })
            .collect(),
    ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(h): Valid<InboundHookInput>,
) -> laravel::Result<Created<NewInboundHook>> {
    let invalid = |d: &str| AppError::WebhookInvalid(d.into());
    if h.name.trim().is_empty() {
        return Err(invalid("nome").into());
    }
    if h.action != "checkin" || h.checkin_list_id.is_none() {
        return Err(invalid("azione: ingresso da una lista").into());
    }
    current.authorize(InboundHookPolicy::manage, ()).await?;
    let token = new_token();
    let id = create!(models::InboundHook {
        name: h.name.trim(),
        token_hash: hash(&token),
        action: &h.action,
        checkin_list_id: h.checkin_list_id,
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_foreign_key_violation() => invalid("lista sconosciuta"),
        _ => e.into(),
    })?
    .id;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    Ok(Created(NewInboundHook {
        id,
        url: format!("{origin}/api/hooks/{token}"),
    }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct InboundHookActive {
    pub active: bool,
}

/// Attiva o disattiva un webhook in entrata: disattivato, il link non fa più nulla. Permesso
/// `webhook.manage`.
#[utoipa::path(put, path = "/inbound-hooks/{inbound_hook}", tag = "webhooks", params(("inbound_hook" = Uuid, Path)),
    request_body = InboundHookActive, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(a): Valid<InboundHookActive>,
) -> laravel::Result<NoContent> {
    current.authorize(InboundHookPolicy::manage, ()).await?;
    let done = update!(models::InboundHook::query().filter(models::InboundHook::id.eq(id)) {
        active: a.active,
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Toglie un webhook in entrata. Permesso `webhook.manage`.
#[utoipa::path(delete, path = "/inbound-hooks/{inbound_hook}", tag = "webhooks", params(("inbound_hook" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(InboundHookPolicy::manage, ()).await?;
    let done = models::InboundHook::query()
        .filter(models::InboundHook::id.eq(id))
        .delete()
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
