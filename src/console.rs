//! Console della piattaforma (analisi §13): gli operatori del servizio entrano con le loro credenziali
//! (cookie `psid`, solo su `/api/platform`), vedono gli enti, li sospendono o li riattivano, ed
//! entrano in un ente per assistenza solo come un suo account, con un motivo e per un tempo
//! limitato. Le scritture fatte in assistenza portano l'operatore nell'audit e ogni accesso di
//! supporto è visibile all'ente.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token, token_hash, verify_password};
use crate::error::{AppError, ErrorBody};
use crate::permissions::ROLE_MANAGE;
use crate::tenancy::Tenant;

const COOKIE: &str = "psid";
/// Tentativi di accesso per email di operatore in 15 minuti.
const OPERATOR_ATTEMPTS: i32 = 10;
const OPERATOR_WINDOW_SECS: i32 = 900;
const SESSION_HOURS: i64 = 8;

/// L'operatore della richiesta, dal cookie della console.
pub struct Operator {
    pub id: Uuid,
    pub name: String,
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Operator {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        s: &S,
    ) -> Result<Self, Self::Rejection> {
        let crate::State(state) = crate::State::<AppState>::from_request_parts(parts, s).await?;
        let state = &state;
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar
            .get(COOKIE)
            .ok_or(AppError::Unauthenticated)?
            .value()
            .to_owned();
        let row: Option<(Uuid, String)> = sqlx::query_as(
            "select o.id, o.name from platform.operator_session s join platform.operator o on o.id = s.operator_id
             where s.token_hash = $1 and s.expires_at > now() and o.active",
        )
        .bind(token_hash(&token))
        .fetch_optional(&state.pool)
        .await?;
        let (id, name) = row.ok_or(AppError::Unauthenticated)?;
        Ok(Self { id, name })
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OperatorLogin {
    pub email: String,
    pub password: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OperatorMe {
    pub name: String,
}

/// Accesso di un operatore della piattaforma.
#[utoipa::path(post, path = "/platform/login", tag = "platform", request_body = OperatorLogin,
    responses((status = 200, body = OperatorMe), (status = 401, body = ErrorBody)))]
pub async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(l): Json<OperatorLogin>,
) -> Result<(CookieJar, Json<OperatorMe>), AppError> {
    // un operatore apre ogni ente: pochi tentativi per email, oltre al limite per IP (guard.rs)
    let key = format!("operator-login|{}", l.email.trim().to_lowercase());
    if crate::guard::hit(&state.pool, &key, OPERATOR_WINDOW_SECS).await? > OPERATOR_ATTEMPTS {
        return Err(AppError::TooManyAttempts);
    }
    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        "select id, name, password_hash from platform.operator where email = lower(trim($1)) and active",
    )
    .bind(&l.email)
    .fetch_optional(&state.pool)
    .await?;
    let Some((id, name, _)) = row.filter(|(_, _, h)| verify_password(&l.password, h)) else {
        return Err(AppError::InvalidCredentials);
    };
    let token = new_token();
    sqlx::query(
        "insert into platform.operator_session (operator_id, token_hash, expires_at)
         values ($1, $2, now() + make_interval(hours => $3))",
    )
    .bind(id)
    .bind(token_hash(&token))
    .bind(SESSION_HOURS as i32)
    .execute(&state.pool)
    .await?;
    let cookie = Cookie::build((COOKIE, token))
        .http_only(true)
        .secure(state.secure_cookies)
        .same_site(SameSite::Strict)
        .path("/api/platform")
        .max_age(time::Duration::hours(SESSION_HOURS))
        .build();
    Ok((jar.add(cookie), Json(OperatorMe { name })))
}

/// L'operatore della sessione.
#[utoipa::path(get, path = "/platform/me", tag = "platform",
    responses((status = 200, body = OperatorMe), (status = 401, body = ErrorBody)))]
pub async fn me(operator: Operator) -> Json<OperatorMe> {
    Json(OperatorMe {
        name: operator.name,
    })
}

/// Esce dalla console.
#[utoipa::path(post, path = "/platform/logout", tag = "platform", responses((status = 204)))]
pub async fn logout(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, StatusCode), AppError> {
    if let Some(c) = jar.get(COOKIE) {
        sqlx::query("delete from platform.operator_session where token_hash = $1")
            .bind(token_hash(c.value()))
            .execute(&state.pool)
            .await?;
    }
    Ok((
        jar.remove(Cookie::build(COOKIE).path("/api/platform")),
        StatusCode::NO_CONTENT,
    ))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PlatformTenant {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    /// `active` o `inactive` (sola lettura).
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub support_accesses: i64,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct TenantQuery {
    /// Cerca nel nome o nell'indirizzo dell'ente.
    pub q: Option<String>,
}

/// Gli enti della piattaforma, dai più recenti, al massimo 100.
#[utoipa::path(get, path = "/platform/tenants", tag = "platform", params(TenantQuery),
    responses((status = 200, body = Vec<PlatformTenant>), (status = 401, body = ErrorBody)))]
pub async fn tenants(
    State(state): State<AppState>,
    _operator: Operator,
    Query(q): Query<TenantQuery>,
) -> Result<Json<Vec<PlatformTenant>>, AppError> {
    let rows = sqlx::query_as(
        "select t.id, t.slug, t.name, t.status, t.created_at,
                (select count(*) from platform.support_access s where s.tenant_id = t.id) as support_accesses
         from platform.tenant t
         where $1::text is null or t.slug ilike '%' || $1 || '%' or t.name ilike '%' || $1 || '%'
         order by t.created_at desc limit 100",
    )
    .bind(
        q.q.as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(crate::persons::like_escape),
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TenantStatusInput {
    /// `active` o `inactive` (sola lettura).
    pub status: String,
}

/// Attiva o disattiva un ente: disattivo, resta consultabile in sola lettura.
#[utoipa::path(post, path = "/platform/tenants/{id}/status", tag = "platform", params(("id" = Uuid, Path)),
    request_body = TenantStatusInput, responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn set_status(
    State(state): State<AppState>,
    operator: Operator,
    Path(id): Path<Uuid>,
    Json(s): Json<TenantStatusInput>,
) -> Result<StatusCode, AppError> {
    if !["active", "inactive"].contains(&s.status.as_str()) {
        return Err(AppError::ConsoleInvalid("stato".into()));
    }
    let done = sqlx::query("update platform.tenant set status = $2 where id = $1")
        .bind(id)
        .bind(&s.status)
        .execute(&state.pool)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tracing::info!(operator = %operator.id, tenant = %id, status = s.status, "stato dell'ente cambiato");
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TenantAccount {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub roles: Vec<String>,
}

/// Gli account con un ruolo di un ente: quelli con cui si può entrare per assistenza.
#[utoipa::path(get, path = "/platform/tenants/{id}/accounts", tag = "platform", params(("id" = Uuid, Path)),
    responses((status = 200, body = Vec<TenantAccount>)))]
pub async fn accounts(
    State(state): State<AppState>,
    _operator: Operator,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<TenantAccount>>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, id).await?;
    let rows = sqlx::query_as(
        "select a.id, a.email, p.first_name || ' ' || p.last_name as name,
                array_agg(distinct coalesce(r.name_i18n ->> 'it', r.key)) as roles
         from account a
         join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
         join role_assignment ra on ra.tenant_id = a.tenant_id and ra.account_id = a.id
         join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
         where a.status = 'active' and current_date >= ra.valid_from
           and (ra.valid_to is null or current_date <= ra.valid_to)
         group by a.id, a.email, p.first_name, p.last_name order by name",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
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
#[utoipa::path(post, path = "/platform/tenants/{id}/support", tag = "platform", params(("id" = Uuid, Path)),
    request_body = SupportInput, responses((status = 201, body = SupportLink), (status = 400, body = ErrorBody)))]
pub async fn support(
    State(state): State<AppState>,
    operator: Operator,
    headers: axum::http::HeaderMap,
    Path(id): Path<Uuid>,
    Json(s): Json<SupportInput>,
) -> Result<(StatusCode, Json<SupportLink>), AppError> {
    if s.reason.trim().chars().count() < 10 || !(5..=60).contains(&s.minutes) {
        return Err(AppError::ConsoleInvalid(
            "motivo (almeno 10 caratteri) e durata da 5 a 60 minuti".into(),
        ));
    }
    let slug: String = sqlx::query_scalar("select slug from platform.tenant where id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut tx = crate::tenancy::begin(&state.pool, id).await?;
    let exists: bool = sqlx::query_scalar(
        "select exists (select 1 from account where id = $1 and status = 'active')",
    )
    .bind(s.account_id)
    .fetch_one(&mut *tx)
    .await?;
    if !exists {
        return Err(AppError::NotFound);
    }
    let handoff = new_token();
    // la sessione nasce all'ingresso: il link porta solo il token d'ingresso, che vale una volta
    let ends_at: DateTime<Utc> = sqlx::query_scalar(
        "insert into platform.support_access (tenant_id, operator_id, account_id, reason, handoff_hash, ends_at)
         values ($1, $2, $3, $4, $5, now() + make_interval(mins => $6)) returning ends_at",
    )
    .bind(id)
    .bind(operator.id)
    .bind(s.account_id)
    .bind(s.reason.trim())
    .bind(token_hash(&handoff))
    .bind(s.minutes)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "insert into audit_log (account_id, operator_id, action, entity, entity_id, after)
         values ($1, $2, 'impersonate', 'account', $1, jsonb_build_object('reason', $3::text))",
    )
    .bind(s.account_id)
    .bind(operator.id)
    .bind(s.reason.trim())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let scheme = if state.secure_cookies {
        "https"
    } else {
        "http"
    };
    // la stessa porta della console (in sviluppo il server del frontend)
    let port = crate::tenancy::link_port(&headers);
    Ok((
        StatusCode::CREATED,
        Json(SupportLink {
            url: format!(
                "{scheme}://{slug}.{}{port}/api/auth/support?h={handoff}",
                state.base_domain
            ),
            ends_at,
        }),
    ))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct HandoffQuery {
    pub h: String,
}

/// L'ingresso di un accesso di supporto sul dominio dell'ente: apre la sessione dell'operatore come
/// l'account scelto, fino alla fine dell'accesso, una volta sola.
#[utoipa::path(get, path = "/auth/support", tag = "auth", params(HandoffQuery),
    responses((status = 303, description = "Al back-office"), (status = 400, body = ErrorBody)))]
pub async fn handoff(
    State(state): State<AppState>,
    tenant: Tenant,
    jar: CookieJar,
    Query(q): Query<HandoffQuery>,
) -> Result<Response, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let claimed: Option<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
        "update platform.support_access set claimed_at = now()
         where tenant_id = $1 and handoff_hash = $2 and claimed_at is null and ends_at > now()
         returning account_id, operator_id, ends_at",
    )
    .bind(tenant.id)
    .bind(token_hash(&q.h))
    .fetch_optional(&mut *tx)
    .await?;
    let (account, operator, ends_at) = claimed.ok_or(AppError::TokenInvalid)?;
    let session = new_token();
    sqlx::query("insert into session (account_id, token_hash, expires_at, operator_id) values ($1, $2, $3, $4)")
        .bind(account)
        .bind(token_hash(&session))
        .bind(ends_at)
        .bind(operator)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((
        jar.add(crate::auth::session_cookie(&state, session)),
        Redirect::to("/"),
    )
        .into_response())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SupportAccess {
    pub id: Uuid,
    pub operator_name: String,
    pub account_email: String,
    pub reason: String,
    pub started_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub claimed_at: Option<DateTime<Utc>>,
    /// Scritture fatte durante l'accesso, dall'audit.
    pub changes: i64,
}

/// Gli accessi di supporto all'ente, con motivo e scritture fatte. Permesso `role.manage`.
#[utoipa::path(get, path = "/support-accesses", tag = "platform", security(("session" = [])),
    responses((status = 200, body = Vec<SupportAccess>)))]
pub async fn accesses(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<SupportAccess>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ROLE_MANAGE).await?;
    let rows = sqlx::query_as(
        "select s.id, o.name as operator_name, a.email as account_email, s.reason, s.started_at, s.ends_at, s.claimed_at,
                (select count(*) from audit_log l where l.operator_id = s.operator_id
                   and l.at between s.started_at and s.ends_at and l.action in ('create', 'update', 'delete')) as changes
         from platform.support_access s
         join platform.operator o on o.id = s.operator_id
         join account a on a.tenant_id = s.tenant_id and a.id = s.account_id
         where s.tenant_id = $1 order by s.started_at desc limit 100",
    )
    .bind(current.tenant.id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Soglie del monitoraggio: un indirizzo che fallisce su più enti, o un ente con tanti fallimenti.
const SPRAY_TENANTS: i64 = 3;
const TENANT_FAILURES: i64 = 50;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FailureByTenant {
    pub slug: String,
    pub name: String,
    pub failures: i64,
    /// Account diversi presi di mira.
    pub accounts: i64,
    pub ips: i64,
    pub last_at: chrono::DateTime<chrono::Utc>,
    /// Oltre la soglia dell'ente.
    pub alert: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FailureByIp {
    pub ip: String,
    pub failures: i64,
    pub tenants: i64,
    pub accounts: i64,
    pub last_at: chrono::DateTime<chrono::Utc>,
    /// Lo stesso indirizzo prova su più enti: probabile attacco con credenziali rubate.
    pub alert: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct LoginFailures {
    pub hours: i32,
    pub total: i64,
    pub by_tenant: Vec<FailureByTenant>,
    pub by_ip: Vec<FailureByIp>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FailuresQuery {
    /// Ore indietro, predefinite 24 (al massimo 720).
    pub hours: Option<i32>,
}

/// Accessi falliti di tutta la piattaforma, per ente e per indirizzo, con gli allarmi.
#[utoipa::path(get, path = "/platform/login-failures", tag = "platform", params(FailuresQuery),
    responses((status = 200, body = LoginFailures), (status = 401, body = ErrorBody)))]
pub async fn login_failures(
    State(state): State<AppState>,
    _operator: Operator,
    Query(q): Query<FailuresQuery>,
) -> Result<Json<LoginFailures>, AppError> {
    let hours = q.hours.unwrap_or(24).clamp(1, 720);
    let total: i64 = sqlx::query_scalar(
        "select count(*) from platform.login_failure where at > now() - make_interval(hours => $1)",
    )
    .bind(hours)
    .fetch_one(&state.pool)
    .await?;
    let by_tenant = sqlx::query_as(
        "select t.slug, t.name, count(*) as failures, count(distinct f.email_hash) as accounts,
                count(distinct f.ip) as ips, max(f.at) as last_at, count(*) >= $2 as alert
         from platform.login_failure f join platform.tenant t on t.id = f.tenant_id
         where f.at > now() - make_interval(hours => $1)
         group by t.slug, t.name order by failures desc limit 50",
    )
    .bind(hours)
    .bind(TENANT_FAILURES)
    .fetch_all(&state.pool)
    .await?;
    let by_ip = sqlx::query_as(
        "select host(f.ip) as ip, count(*) as failures, count(distinct f.tenant_id) as tenants,
                count(distinct f.email_hash) as accounts, max(f.at) as last_at,
                count(distinct f.tenant_id) >= $2 as alert
         from platform.login_failure f
         where f.at > now() - make_interval(hours => $1) and f.ip is not null
         group by f.ip order by tenants desc, failures desc limit 50",
    )
    .bind(hours)
    .bind(SPRAY_TENANTS)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(LoginFailures {
        hours,
        total,
        by_tenant,
        by_ip,
    }))
}
