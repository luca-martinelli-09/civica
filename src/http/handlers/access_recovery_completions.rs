//! La conclusione di una pratica di recupero dell'accesso: il nuovo amministratore riceve l'invito.

use axum::http::HeaderMap;
use laravel::http::NoContent;
use laravel::model::create;
use laravel::prelude::{Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::access_recoveries::{invalid, origin};
use crate::support::time::to_utc;
use crate::tenancy::Tenant;

/// Conclude la pratica: dopo l'attesa e senza opposizioni il nuovo amministratore riceve l'invito.
#[utoipa::path(post, path = "/platform/recoveries/{recovery}/completion", tag = "platform", params(("recovery" = Uuid, Path)),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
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
        // per prima: un'opposizione arrivata adesso ferma tutto, una che arriva dopo trova la pratica chiusa
        if !crate::actions::data::access_recoveries::mark_completed(id, operator.id).await? {
            return Err(AppError::RecoveryObjected.into());
        }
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
