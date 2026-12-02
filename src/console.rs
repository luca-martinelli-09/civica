//! Console della piattaforma (analisi §13): gli operatori del servizio entrano con le loro credenziali
//! (cookie `psid`, solo su `/api/platform`), vedono gli enti, li sospendono o li riattivano, ed
//! entrano in un ente per assistenza solo come un suo account, con un motivo e per un tempo
//! limitato. Le scritture fatte in assistenza portano l'operatore nell'audit e ogni accesso di
//! supporto è visibile all'ente.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token, token_hash};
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
        let _state = &state;
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar
            .get(COOKIE)
            .ok_or(AppError::Unauthenticated)?
            .value()
            .to_owned();
        let row: Option<(Uuid, String)> = db::table("platform.operator_session as s")
            .join(
                "platform.operator as o",
                col("o.id").eq(col("s.operator_id")),
            )
            .select(["o.id", "o.name"])
            .filter(
                col("s.token_hash").eq(token_hash(&token))
                    & db::raw!("s.expires_at > now()")
                    & col("o.active").eq(true),
            )
            .first()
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
    if crate::guard::hit(&key, OPERATOR_WINDOW_SECS).await? > OPERATOR_ATTEMPTS {
        return Err(AppError::TooManyAttempts);
    }
    let email = &l.email;
    let row: Option<(Uuid, String, String)> = db::table("platform.operator")
        .select(["id", "name", "password_hash"])
        .filter(db::raw!("email = lower(trim({email}))") & col("active").eq(true))
        .first()
        .await?;
    let hash = row.as_ref().map(|(_, _, hash)| hash.as_str());
    let checked = crate::auth::check_password(&l.password, hash).await;
    let Some((id, name, _)) = row.filter(|_| checked != crate::auth::Checked::Wrong) else {
        return Err(AppError::InvalidCredentials);
    };
    if checked == crate::auth::Checked::Rehash {
        db::table("platform.operator")
            .filter(col("id").eq(id))
            .update(values! { password_hash: crate::auth::hash_password(&l.password).await? })
            .await?;
    }
    let token = new_token();
    let hours = SESSION_HOURS;
    db::table("platform.operator_session")
        .insert(values! {
            operator_id: id,
            token_hash: token_hash(&token),
            expires_at: db::raw!("now() + make_interval(hours => {hours}::int)"),
        })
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
pub async fn logout(jar: CookieJar) -> Result<(CookieJar, StatusCode), AppError> {
    if let Some(c) = jar.get(COOKIE) {
        db::table("platform.operator_session")
            .filter(col("token_hash").eq(token_hash(c.value())))
            .delete()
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
    _operator: Operator,
    Query(q): Query<TenantQuery>,
) -> Result<Json<Vec<PlatformTenant>>, AppError> {
    // SQL: ricerca facoltativa, conteggio da sottoquery, date chrono del contratto
    let rows = crate::sql::query(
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
            .map(crate::actions::persons::like_escape),
    ).all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TenantStatusInput {
    /// `active` o `inactive` (sola lettura).
    pub status: String,
}

/// Attiva o disattiva un ente: disattivo, resta consultabile in sola lettura.
#[utoipa::path(post, path = "/platform/tenants/{tenant}/status", tag = "platform", params(("tenant" = Uuid, Path)),
    request_body = TenantStatusInput, responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn set_status(
    operator: Operator,
    Path(id): Path<Uuid>,
    Json(s): Json<TenantStatusInput>,
) -> Result<StatusCode, AppError> {
    if !["active", "inactive"].contains(&s.status.as_str()) {
        return Err(AppError::ConsoleInvalid("stato".into()));
    }
    let done = db::table("platform.tenant")
        .filter(col("id").eq(id))
        .update(values! { status: &s.status })
        .await?;
    if done == 0 {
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
#[utoipa::path(get, path = "/platform/tenants/{tenant}/accounts", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 200, body = Vec<TenantAccount>)))]
pub async fn accounts(
    _operator: Operator,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<TenantAccount>>, AppError> {
    crate::tenancy::run(id, async || {
        // SQL: i ruoli di oggi in un `array_agg`
        let rows = crate::sql::query(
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
        .all()
        .await?;
        Ok(Json(rows))
    })
    .await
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
#[utoipa::path(post, path = "/platform/tenants/{tenant}/support", tag = "platform", params(("tenant" = Uuid, Path)),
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
        return Err(AppError::NotFound);
    }
    let handoff = new_token();
    // la sessione nasce all'ingresso: il link porta solo il token d'ingresso, che vale una volta
    // SQL: `insert … returning` della fine col tempo del database, data chrono del contratto
    let ends_at: DateTime<Utc> = crate::sql::query(
        "insert into platform.support_access (tenant_id, operator_id, account_id, reason, handoff_hash, ends_at)
         values ($1, $2, $3, $4, $5, now() + make_interval(mins => $6)) returning ends_at",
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
}).await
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
    tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    session: laravel::session::Session,
    Query(q): Query<HandoffQuery>,
) -> Result<Response, AppError> {
    // SQL: `update … returning`: il token d'ingresso si consuma nella stessa istruzione che lo cerca
    let claimed: Option<(Uuid, Uuid, DateTime<Utc>)> = crate::sql::query(
        "update platform.support_access set claimed_at = now()
         where tenant_id = $1 and handoff_hash = $2 and claimed_at is null and ends_at > now()
         returning account_id, operator_id, ends_at",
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
    pub started_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub claimed_at: Option<DateTime<Utc>>,
    /// Scritture fatte durante l'accesso, dall'audit.
    pub changes: i64,
}

/// Gli accessi di supporto all'ente, con motivo e scritture fatte. Permesso `role.manage`.
#[utoipa::path(get, path = "/support-accesses", tag = "platform", security(("session" = [])),
    responses((status = 200, body = Vec<SupportAccess>)))]
pub async fn accesses(current: CurrentAccount) -> Result<Json<Vec<SupportAccess>>, AppError> {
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
    _operator: Operator,
    Query(q): Query<FailuresQuery>,
) -> Result<Json<LoginFailures>, AppError> {
    let hours = q.hours.unwrap_or(24).clamp(1, 720);
    let total = db::table("platform.login_failure")
        .filter(db::raw!(
            "at > now() - make_interval(hours => {hours}::int)"
        ))
        .count()
        .await? as i64;
    // SQL: conteggi distinti per ente e soglia d'allarme, date chrono del contratto
    let by_tenant = crate::sql::query(
        "select t.slug, t.name, count(*) as failures, count(distinct f.email_hash) as accounts,
                count(distinct f.ip) as ips, max(f.at) as last_at, count(*) >= $2 as alert
         from platform.login_failure f join platform.tenant t on t.id = f.tenant_id
         where f.at > now() - make_interval(hours => $1)
         group by t.slug, t.name order by failures desc limit 50",
    )
    .bind(hours)
    .bind(TENANT_FAILURES)
    .all()
    .await?;
    // SQL: conteggi distinti per indirizzo (`host(ip)`) e soglia d'allarme
    let by_ip = crate::sql::query(
        "select host(f.ip) as ip, count(*) as failures, count(distinct f.tenant_id) as tenants,
                count(distinct f.email_hash) as accounts, max(f.at) as last_at,
                count(distinct f.tenant_id) >= $2 as alert
         from platform.login_failure f
         where f.at > now() - make_interval(hours => $1) and f.ip is not null
         group by f.ip order by tenants desc, failures desc limit 50",
    )
    .bind(hours)
    .bind(SPRAY_TENANTS)
    .all()
    .await?;
    Ok(Json(LoginFailures {
        hours,
        total,
        by_tenant,
        by_ip,
    }))
}
