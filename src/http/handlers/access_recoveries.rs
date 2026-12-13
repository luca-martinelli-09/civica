//! Recupero dell'accesso per un ente rimasto senza amministratori (analisi §13.3). L'operatore apre
//! la pratica dalla console dopo aver visto documento e atto del legale rappresentante e ne scrive
//! il verbale; i vecchi amministratori ricevono un avviso con il link per opporsi; solo dopo
//! l'attesa e senza opposizioni il nuovo amministratore riceve l'invito con il ruolo di sistema.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::data::access_recoveries::{AccessRecovery, AccessRecoveryInput};
use crate::auth::{Operator, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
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
    let admins = crate::actions::data::access_recoveries::former_admins().await?;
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
    let row = crate::actions::data::access_recoveries::open(
        id,
        operator.id,
        &r,
        &email,
        wait,
        admins.len() as i32,
        &token_hash(&token),
    )
    .await?;
    crate::actions::data::access_recoveries::audit_open(operator.id, row.id, &email).await?;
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
    let rows = crate::actions::data::access_recoveries::list().await?;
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
    let case = crate::actions::data::access_recoveries::case(id)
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
        let known = crate::actions::data::access_recoveries::person_of_email(&email).await?;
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
        crate::actions::data::access_recoveries::grant_admin(account).await?;
        crate::actions::data::access_recoveries::mark_completed(id, operator.id).await?;
        crate::actions::console::record(
            &operator,
            "access_recovery.complete",
            Some(("tenant", tenant_id)),
            json!({ "recovery": id, "new_admin": email }),
        )
        .await?;
        Ok(NoContent)
    })
    .await
}
