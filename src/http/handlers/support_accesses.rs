//! Accessi di supporto: l'operatore entra in un ente solo come un suo account, con un motivo e per
//! un tempo limitato; le scritture portano l'operatore nell'audit e l'ente vede ogni accesso.

use crate::http::Query;
use crate::http::Valid;
use axum::response::{IntoResponse, Redirect, Response};
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::http::{Created, Json};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, Operator, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::permissions::ROLE_MANAGE;
use crate::sql::Fetch as _;
use crate::tenancy::Tenant;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct SupportInput {
    pub account_id: Uuid,
    /// Perché si entra (almeno 10 caratteri): l'ente lo legge.
    pub reason: String,
    /// Durata, da 5 a 60 minuti.
    pub minutes: i32,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SupportLink {
    /// Il link d'ingresso nell'ente: vale una volta.
    pub url: String,
    pub ends_at: DateTime<Utc>,
}

/// Apre un accesso di supporto: una sessione a tempo come quell'account, registrata e visibile
/// all'ente.
#[utoipa::path(post, path = "/platform/tenants/{tenant}/support", tag = "platform", params(("tenant" = Uuid, Path)),
    request_body = SupportInput, responses((status = 201, body = SupportLink), (status = 400, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    operator: Operator,
    headers: axum::http::HeaderMap,
    Params(id): Params<Uuid>,
    Valid(s): Valid<SupportInput>,
) -> laravel::Result<Created<SupportLink>> {
    if s.reason.trim().chars().count() < 10 || !(5..=60).contains(&s.minutes) {
        return Err(AppError::ConsoleInvalid(
            "motivo (almeno 10 caratteri) e durata da 5 a 60 minuti".into(),
        )
        .into());
    }
    let slug: String = db::table("platform.tenant")
        .filter(col("id").eq(id))
        .value("slug")
        .await?
        .ok_or(AppError::NotFound)?;
    crate::tenancy::run(id, async || {
    let exists = db::table("account")
        .filter(col("id").eq(s.account_id) & col("status").eq("active"))
        .exists()
        .await?;
    if !exists {
        return Err(AppError::NotFound.into());
    }
    let handoff = new_token();
    // la sessione nasce all'ingresso: il link porta solo il token d'ingresso, che vale una volta
    // SQL: `insert … returning` della fine col tempo del database, data chrono del contratto
    let ends_at: DateTime<Utc> = crate::sql::query(
        "insert into platform.support_access (tenant_id, operator_id, account_id, reason, handoff_hash, ends_at)
         values ($1, $2, $3, $4, $5, now() + make_interval(mins => $6)) returning ends_at at time zone 'UTC'",
    )
    .bind(id)
    .bind(operator.id)
    .bind(s.account_id)
    .bind(s.reason.trim())
    .bind(token_hash(&handoff))
    .bind(s.minutes).scalar_one()
    .await?;
    db::table("audit_log")
        .insert(values! {
            account_id: s.account_id,
            operator_id: operator.id,
            action: "impersonate",
            entity: "account",
            entity_id: s.account_id,
            after: serde_json::json!({ "reason": s.reason.trim() }),
        })
        .await?;
    let scheme = if state.secure_cookies {
        "https"
    } else {
        "http"
    };
    // la stessa porta della console (in sviluppo il server del frontend)
    let port = crate::tenancy::link_port(&headers);
    Ok(Created(SupportLink {
            url: format!(
                "{scheme}://{slug}.{}{port}/api/auth/support?h={handoff}",
                state.base_domain
            ),
            ends_at,
        }))
}).await
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HandoffQuery {
    pub h: String,
}

/// L'ingresso di un accesso di supporto sul dominio dell'ente: apre la sessione dell'operatore come
/// l'account scelto, fino alla fine dell'accesso, una volta sola.
#[utoipa::path(get, path = "/auth/support", tag = "auth", params(HandoffQuery),
    responses((status = 303, description = "Al back-office"), (status = 400, body = ErrorBody)))]
pub async fn claim(
    tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    session: laravel::session::Session,
    Query(q): Query<HandoffQuery>,
) -> laravel::Result<Response> {
    // SQL: `update … returning`: il token d'ingresso si consuma nella stessa istruzione che lo cerca
    let claimed: Option<(Uuid, Uuid, DateTime<Utc>)> = crate::sql::query(
        "update platform.support_access set claimed_at = now()
         where tenant_id = $1 and handoff_hash = $2 and claimed_at is null and ends_at > now()
         returning account_id, operator_id, ends_at at time zone 'UTC'",
    )
    .bind(tenant.id)
    .bind(token_hash(&q.h))
    .optional()
    .await?;
    let (account, operator, ends_at) = claimed.ok_or(AppError::TokenInvalid)?;
    let account = crate::models::Account::find_or_fail(account).await?;
    auth.login(&account).await?;
    session.put(
        crate::auth::SUPPORT,
        crate::auth::Support {
            operator,
            until: ends_at,
        },
    );
    Ok(Redirect::to("/").into_response())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SupportAccess {
    pub id: Uuid,
    pub operator_name: String,
    pub account_email: String,
    pub reason: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub started_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub ends_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub claimed_at: Option<DateTime<Utc>>,
    /// Scritture fatte durante l'accesso, dall'audit.
    pub changes: i64,
}

/// Gli accessi di supporto all'ente, con motivo e scritture fatte. Permesso `role.manage`.
#[utoipa::path(get, path = "/support-accesses", tag = "platform", security(("session" = [])),
    responses((status = 200, body = Vec<SupportAccess>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<SupportAccess>>> {
    current.require(ROLE_MANAGE).await?;
    // SQL: modifiche contate da una sottoquery sull'audit, date chrono del contratto
    let rows = crate::sql::query(
        "select s.id, o.name as operator_name, a.email as account_email, s.reason, s.started_at, s.ends_at, s.claimed_at,
                (select count(*) from audit_log l where l.operator_id = s.operator_id
                   and l.at between s.started_at and s.ends_at and l.action in ('create', 'update', 'delete')) as changes
         from platform.support_access s
         join platform.operator o on o.id = s.operator_id
         join account a on a.tenant_id = s.tenant_id and a.id = s.account_id
         where s.tenant_id = $1 order by s.started_at desc limit 100",
    )
    .bind(current.tenant.id).all()
    .await?;
    Ok(Json(rows))
}
