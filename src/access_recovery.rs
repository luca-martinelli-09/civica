//! Recupero dell'accesso per un ente rimasto senza amministratori (analisi §13.3). L'operatore apre
//! la pratica dalla console dopo aver visto documento e atto del legale rappresentante e ne scrive
//! il verbale; i vecchi amministratori ricevono un avviso con il link per opporsi; solo dopo
//! l'attesa e senza opposizioni il nuovo amministratore riceve l'invito con il ruolo di sistema.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{new_token, token_hash};
use crate::console::Operator;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::tenancy::Tenant;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::RecoveryInvalid(why.into())
}

/// L'indirizzo dell'ente sul suo dominio, con la porta della console in sviluppo.
fn origin(state: &AppState, headers: &HeaderMap, slug: &str) -> String {
    let scheme = if state.secure_cookies {
        "https"
    } else {
        "http"
    };
    let port = crate::tenancy::link_port(headers);
    format!("{scheme}://{slug}.{}{port}", state.base_domain)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AccessRecoveryInput {
    pub representative_name: String,
    pub representative_tax_code: String,
    /// L'operatore ha visto documento d'identità e atto di nomina.
    pub document_checked: bool,
    /// Il verbale della verifica (almeno 20 caratteri).
    pub minutes: String,
    pub new_admin_first_name: String,
    pub new_admin_last_name: String,
    pub new_admin_email: String,
    /// Giorni d'attesa prima dell'invito, almeno 3 (predefiniti 7).
    pub wait_days: Option<i32>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AccessRecovery {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub representative_name: String,
    pub new_admin_email: String,
    pub opened_at: DateTime<Utc>,
    pub wait_until: DateTime<Utc>,
    /// Vecchi amministratori avvisati.
    pub notified: i32,
    pub objected_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Apre la pratica di recupero e avvisa i vecchi amministratori.
#[utoipa::path(post, path = "/platform/tenants/{id}/recovery", tag = "platform", params(("id" = Uuid, Path)),
    request_body = AccessRecoveryInput, responses((status = 201, body = AccessRecovery), (status = 400, body = ErrorBody)))]
pub async fn open(
    State(state): State<AppState>,
    operator: Operator,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(r): Json<AccessRecoveryInput>,
) -> Result<(StatusCode, Json<AccessRecovery>), AppError> {
    let wait = r.wait_days.unwrap_or(7);
    let email = r.new_admin_email.trim().to_lowercase();
    if !r.document_checked {
        return Err(invalid("serve la verifica del documento e della nomina"));
    }
    if r.minutes.trim().chars().count() < 20 || wait < 3 || !email.contains('@') {
        return Err(invalid(
            "verbale (almeno 20 caratteri), attesa di almeno 3 giorni ed email",
        ));
    }
    if r.representative_name.trim().is_empty() || r.representative_tax_code.trim().len() != 16 {
        return Err(invalid(
            "legale rappresentante e codice fiscale (16 caratteri)",
        ));
    }
    let tenant = crate::tenancy::by_id(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let token = new_token();
    let mut tx = crate::tenancy::begin(&state.pool, id).await?;
    // i vecchi amministratori: chi ha avuto il ruolo di sistema, anche scaduto
    let admins: Vec<(Uuid, String, String)> = sqlx::query_as(
        "select distinct p.id, a.email, p.first_name from account a
         join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
         join role_assignment ra on ra.tenant_id = a.tenant_id and ra.account_id = a.id
         join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id and r.is_system and r.key = 'admin'
         where a.status <> 'disabled'",
    )
    .fetch_all(&mut *tx)
    .await?;
    let link = format!(
        "{}/opposizione/{token}",
        origin(&state, &headers, &tenant.slug)
    );
    for (person, address, name) in &admins {
        enqueue_email(
            &mut tx,
            NewEmail {
                person_id: Some(*person),
                recipient: address,
                template: "access-recovery-notice",
                locale: &tenant.default_locale,
                payload: json!({"name": name, "tenant": tenant.name, "representative": r.representative_name.trim(),
                                "new_admin": email, "days": wait.to_string(), "secret_link": link}),
            },
        )
        .await?;
    }
    let row: AccessRecovery = sqlx::query_as(
        "insert into platform.access_recovery (tenant_id, operator_id, representative_name, representative_tax_code,
             document_checked, minutes, new_admin_first_name, new_admin_last_name, new_admin_email, wait_until,
             notified, objection_hash)
         values ($1, $2, $3, upper($4), true, $5, $6, $7, $8, now() + make_interval(days => $9), $10, $11)
         returning id, tenant_id, (select name from platform.tenant where id = tenant_id) as tenant_name,
                   representative_name, new_admin_email, opened_at, wait_until, notified, objected_at,
                   completed_at",
    )
    .bind(id)
    .bind(operator.id)
    .bind(r.representative_name.trim())
    .bind(r.representative_tax_code.trim())
    .bind(r.minutes.trim())
    .bind(r.new_admin_first_name.trim())
    .bind(r.new_admin_last_name.trim())
    .bind(&email)
    .bind(wait)
    .bind(admins.len() as i32)
    .bind(token_hash(&token))
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "insert into audit_log (operator_id, action, entity, entity_id, after)
         values ($1, 'create', 'access_recovery', $2, jsonb_build_object('new_admin', $3::text))",
    )
    .bind(operator.id)
    .bind(row.id)
    .bind(&email)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// Le pratiche di recupero, dalle più recenti.
#[utoipa::path(get, path = "/platform/recoveries", tag = "platform",
    responses((status = 200, body = Vec<AccessRecovery>)))]
pub async fn list(
    State(state): State<AppState>,
    _operator: Operator,
) -> Result<Json<Vec<AccessRecovery>>, AppError> {
    let rows = sqlx::query_as(
        "select r.id, r.tenant_id, t.name as tenant_name, r.representative_name, r.new_admin_email, r.opened_at,
                r.wait_until, r.notified, r.objected_at, r.completed_at
         from platform.access_recovery r join platform.tenant t on t.id = r.tenant_id
         order by r.opened_at desc limit 100",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

/// Conclude la pratica: dopo l'attesa e senza opposizioni il nuovo amministratore riceve l'invito.
#[utoipa::path(post, path = "/platform/recoveries/{id}/complete", tag = "platform", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn complete(
    State(state): State<AppState>,
    operator: Operator,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    type Case = (
        Uuid,
        String,
        String,
        String,
        DateTime<Utc>,
        Option<DateTime<Utc>>,
        Option<DateTime<Utc>>,
    );
    let case: Case = sqlx::query_as(
        "select tenant_id, new_admin_first_name, new_admin_last_name, new_admin_email, wait_until, objected_at,
                completed_at
         from platform.access_recovery where id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound)?;
    let (tenant_id, first, last, email, wait_until, objected, completed) = case;
    if completed.is_some() {
        return Err(invalid("pratica già conclusa"));
    }
    if objected.is_some() {
        return Err(AppError::RecoveryObjected);
    }
    if wait_until > Utc::now() {
        return Err(AppError::RecoveryWaiting);
    }
    let tenant: Tenant = crate::tenancy::by_id(&state.pool, tenant_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut tx = crate::tenancy::begin_by(&state.pool, tenant_id, None, Some(operator.id)).await?;
    let person: Uuid = match sqlx::query_scalar::<_, Uuid>(
        "select person_id from account where lower(email) = $1",
    )
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await?
    {
        Some(p) => p,
        None => sqlx::query_scalar(
            "insert into person (first_name, last_name, email) values ($1, $2, $3) returning id",
        )
        .bind(&first)
        .bind(&last)
        .bind(&email)
        .fetch_one(&mut *tx)
        .await?,
    };
    let account = crate::recovery::invite_person(
        &mut tx,
        &tenant,
        person,
        &email,
        &origin(&state, &headers, &tenant.slug),
    )
    .await?;
    sqlx::query(
        "insert into role (key, name_i18n, is_system) values ('admin', '{\"it\": \"Amministratore\", \"en\": \"Administrator\"}', true)
         on conflict (tenant_id, key) do nothing",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "insert into role_assignment (account_id, role_id) select $1, id from role where key = 'admin'
         and not exists (select 1 from role_assignment ra join role r on r.id = ra.role_id
                         where ra.account_id = $1 and r.key = 'admin' and ra.valid_to is null)",
    )
    .bind(account)
    .execute(&mut *tx)
    .await?;
    sqlx::query("update platform.access_recovery set completed_at = now(), completed_by_operator_id = $2 where id = $1")
        .bind(id)
        .bind(operator.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RecoveryNotice {
    pub representative_name: String,
    pub new_admin_email: String,
    pub wait_until: DateTime<Utc>,
    pub objected: bool,
    pub completed: bool,
}

/// La pratica dal link dell'avviso: chi la chiede e fino a quando ci si può opporre. Pubblica.
#[utoipa::path(get, path = "/public/access-recovery/{token}", tag = "public", params(("token" = String, Path)),
    responses((status = 200, body = RecoveryNotice), (status = 404, body = ErrorBody)))]
pub async fn notice(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(token): Path<String>,
) -> Result<Json<RecoveryNotice>, AppError> {
    let row: (String, String, DateTime<Utc>, bool, bool) = sqlx::query_as(
        "select representative_name, new_admin_email, wait_until, objected_at is not null, completed_at is not null
         from platform.access_recovery where tenant_id = $1 and objection_hash = $2",
    )
    .bind(tenant.id)
    .bind(token_hash(&token))
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound)?;
    Ok(Json(RecoveryNotice {
        representative_name: row.0,
        new_admin_email: row.1,
        wait_until: row.2,
        objected: row.3,
        completed: row.4,
    }))
}

/// L'opposizione di un vecchio amministratore: ferma la pratica. Pubblica, dal link dell'avviso.
#[utoipa::path(post, path = "/public/access-recovery/{token}/object", tag = "public", params(("token" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn object(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(token): Path<String>,
) -> Result<StatusCode, AppError> {
    let done = sqlx::query(
        "update platform.access_recovery set objected_at = now()
         where tenant_id = $1 and objection_hash = $2 and objected_at is null and completed_at is null",
    )
    .bind(tenant.id)
    .bind(token_hash(&token))
    .execute(&state.pool)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
