//! Recupero dell'accesso per un ente rimasto senza amministratori (analisi §13.3). L'operatore apre
//! la pratica dalla console dopo aver visto documento e atto del legale rappresentante e ne scrive
//! il verbale; i vecchi amministratori ricevono un avviso con il link per opporsi; solo dopo
//! l'attesa e senza opposizioni il nuovo amministratore riceve l'invito con il ruolo di sistema.

use crate::http::Valid;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Inject, Params};
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{Operator, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::sql::Fetch as _;
use crate::support::time::to_utc;
use crate::tenancy::Tenant;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::RecoveryInvalid(why.into())
}

/// L'indirizzo dell'ente sul suo dominio, con la porta della console in sviluppo.
pub(crate) fn origin(state: &AppState, headers: &HeaderMap, slug: &str) -> String {
    let scheme = if state.secure_cookies {
        "https"
    } else {
        "http"
    };
    let port = crate::tenancy::link_port(headers);
    format!("{scheme}://{slug}.{}{port}", state.base_domain)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub opened_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub wait_until: DateTime<Utc>,
    /// Vecchi amministratori avvisati.
    pub notified: i32,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub objected_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub completed_at: Option<DateTime<Utc>>,
}

/// Apre la pratica di recupero e avvisa i vecchi amministratori.
#[utoipa::path(post, path = "/platform/tenants/{tenant}/recovery", tag = "platform", params(("tenant" = Uuid, Path)),
    request_body = AccessRecoveryInput, responses((status = 201, body = AccessRecovery), (status = 400, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    operator: Operator,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(r): Valid<AccessRecoveryInput>,
) -> laravel::Result<Created<AccessRecovery>> {
    let wait = r.wait_days.unwrap_or(7);
    let email = r.new_admin_email.trim().to_lowercase();
    if !r.document_checked {
        return Err(invalid("serve la verifica del documento e della nomina").into());
    }
    if r.minutes.trim().chars().count() < 20 || wait < 3 || !email.contains('@') {
        return Err(
            invalid("verbale (almeno 20 caratteri), attesa di almeno 3 giorni ed email").into(),
        );
    }
    if r.representative_name.trim().is_empty() || r.representative_tax_code.trim().len() != 16 {
        return Err(invalid("legale rappresentante e codice fiscale (16 caratteri)").into());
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
                source: None,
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
    crate::actions::console::record(
        &operator,
        "access_recovery.open",
        Some(("tenant", id)),
        json!({ "recovery": row.id, "new_admin": email, "wait_days": wait }),
    )
    .await?;
    Ok(Created(row))
}).await
}

/// Le pratiche di recupero, dalle più recenti.
#[utoipa::path(get, path = "/platform/recoveries", tag = "platform",
    responses((status = 200, body = Vec<AccessRecovery>)))]
pub async fn index(_operator: Operator) -> laravel::Result<Json<Vec<AccessRecovery>>> {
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
    state: Inject<AppState>,
    operator: Operator,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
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
        return Err(invalid("pratica già conclusa").into());
    }
    if objected.is_some() {
        return Err(AppError::RecoveryObjected.into());
    }
    if to_utc(wait_until) > crate::support::time::now_utc() {
        return Err(AppError::RecoveryWaiting.into());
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
    crate::actions::console::record(
        &operator,
        "access_recovery.complete",
        Some(("tenant", tenant_id)),
        json!({ "recovery": id, "new_admin": email }),
    )
    .await?;
    Ok(NoContent)
}).await
}
