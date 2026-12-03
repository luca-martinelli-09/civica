//! Recupero dell'accesso per un ente rimasto senza amministratori (analisi §13.3). L'operatore apre
//! la pratica dalla console dopo aver visto documento e atto del legale rappresentante e ne scrive
//! il verbale; i vecchi amministratori ricevono un avviso con il link per opporsi; solo dopo
//! l'attesa e senza opposizioni il nuovo amministratore riceve l'invito con il ruolo di sistema.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::model::create;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{new_token, token_hash};
use crate::console::Operator;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::support::time::to_utc;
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
#[utoipa::path(post, path = "/platform/tenants/{tenant}/recovery", tag = "platform", params(("tenant" = Uuid, Path)),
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
    let tenant = crate::tenancy::by_id(id).await?.ok_or(AppError::NotFound)?;
    let token = new_token();
    crate::tenancy::run(id, async || {
    // i vecchi amministratori: chi ha avuto il ruolo di sistema, anche scaduto
    let admins: Vec<(Uuid, String, String)> = db::table("account as a")
        .join(
            "person as p",
            col("p.tenant_id").eq(col("a.tenant_id")) & col("p.id").eq(col("a.person_id")),
        )
        .join(
            "role_assignment as ra",
            col("ra.tenant_id").eq(col("a.tenant_id")) & col("ra.account_id").eq(col("a.id")),
        )
        .join(
            "role as r",
            col("r.tenant_id").eq(col("ra.tenant_id"))
                & col("r.id").eq(col("ra.role_id"))
                & col("r.is_system").eq(true)
                & col("r.key").eq("admin"),
        )
        .select(["p.id", "a.email", "p.first_name"])
        .filter(col("a.status").ne("disabled"))
        .distinct()
        .get()
        .await?;
    let link = format!(
        "{}/opposizione/{token}",
        origin(&state, &headers, &tenant.slug)
    );
    for (person, address, name) in &admins {
        enqueue_email(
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
    // SQL: `insert … returning` col nome dell'ente da una sottoquery e date chrono del contratto
    let row: AccessRecovery = crate::sql::query(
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
    .bind(token_hash(&token)).one()
    .await?;
    db::table("audit_log")
        .insert(values! {
            operator_id: operator.id,
            action: "create",
            entity: "access_recovery",
            entity_id: row.id,
            after: json!({ "new_admin": email }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(row)))
}).await
}

/// Le pratiche di recupero, dalle più recenti.
#[utoipa::path(get, path = "/platform/recoveries", tag = "platform",
    responses((status = 200, body = Vec<AccessRecovery>)))]
pub async fn list(_operator: Operator) -> Result<Json<Vec<AccessRecovery>>, AppError> {
    // SQL: date chrono del contratto, col nome dell'ente
    let rows = crate::sql::query(
        "select r.id, r.tenant_id, t.name as tenant_name, r.representative_name, r.new_admin_email, r.opened_at,
                r.wait_until, r.notified, r.objected_at, r.completed_at
         from platform.access_recovery r join platform.tenant t on t.id = r.tenant_id
         order by r.opened_at desc limit 100",
    ).all()
    .await?;
    Ok(Json(rows))
}

/// Conclude la pratica: dopo l'attesa e senza opposizioni il nuovo amministratore riceve l'invito.
#[utoipa::path(post, path = "/platform/recoveries/{recovery}/complete", tag = "platform", params(("recovery" = Uuid, Path)),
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
        Timestamp,
        Option<Timestamp>,
        Option<Timestamp>,
    );
    let case: Case = db::table("platform.access_recovery")
        .select([
            "tenant_id",
            "new_admin_first_name",
            "new_admin_last_name",
            "new_admin_email",
            "wait_until",
            "objected_at",
            "completed_at",
        ])
        .filter(col("id").eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (tenant_id, first, last, email, wait_until, objected, completed) = case;
    if completed.is_some() {
        return Err(invalid("pratica già conclusa"));
    }
    if objected.is_some() {
        return Err(AppError::RecoveryObjected);
    }
    if to_utc(wait_until) > Utc::now() {
        return Err(AppError::RecoveryWaiting);
    }
    let tenant: Tenant = crate::tenancy::by_id(tenant_id)
        .await?
        .ok_or(AppError::NotFound)?;
    crate::tenancy::run_by(tenant_id, None, Some(operator.id), async || {
    let known: Option<Uuid> = db::table("account")
        .filter(db::raw!("lower(email) = {email}"))
        .value("person_id")
        .await?;
    let person = match known {
        Some(p) => p,
        None => {
            create!(crate::models::Person {
                first_name: &first,
                last_name: &last,
                email: Some(email.clone()),
            })
            .await?
            .id
        }
    };
    let account = crate::actions::accounts::invite_person(
        &tenant,
        person,
        &email,
        &origin(&state, &headers, &tenant.slug),
    )
    .await?;
    db::table("role")
        .insert_or_ignore(values! {
            key: "admin",
            name_i18n: json!({ "it": "Amministratore", "en": "Administrator" }),
            is_system: true,
        })
        .await?;
    // SQL: `insert … select … where not exists`: il ruolo una volta sola, nella stessa istruzione
    crate::sql::query(
        "insert into role_assignment (account_id, role_id) select $1, id from role where key = 'admin'
         and not exists (select 1 from role_assignment ra join role r on r.id = ra.role_id
                         where ra.account_id = $1 and r.key = 'admin' and ra.valid_to is null)",
    )
    .bind(account).exec()
    .await?;
    db::table("platform.access_recovery")
        .filter(col("id").eq(id))
        .update(values! { completed_at: db::raw!("now()"), completed_by_operator_id: operator.id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}).await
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
    tenant: Tenant,
    Path(token): Path<String>,
) -> Result<Json<RecoveryNotice>, AppError> {
    let row: (String, String, Timestamp, bool, bool) = db::table("platform.access_recovery")
        .select((
            "representative_name",
            "new_admin_email",
            "wait_until",
            db::raw!("objected_at is not null").alias("objected"),
            db::raw!("completed_at is not null").alias("completed"),
        ))
        .filter(col("tenant_id").eq(tenant.id) & col("objection_hash").eq(token_hash(&token)))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(RecoveryNotice {
        representative_name: row.0,
        new_admin_email: row.1,
        wait_until: to_utc(row.2),
        objected: row.3,
        completed: row.4,
    }))
}

/// L'opposizione di un vecchio amministratore: ferma la pratica. Pubblica, dal link dell'avviso.
#[utoipa::path(post, path = "/public/access-recovery/{token}/object", tag = "public", params(("token" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn object(tenant: Tenant, Path(token): Path<String>) -> Result<StatusCode, AppError> {
    let done = db::table("platform.access_recovery")
        .filter(
            col("tenant_id").eq(tenant.id)
                & col("objection_hash").eq(token_hash(&token))
                & col("objected_at").is_null()
                & col("completed_at").is_null(),
        )
        .update(values! { objected_at: db::raw!("now()") })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
