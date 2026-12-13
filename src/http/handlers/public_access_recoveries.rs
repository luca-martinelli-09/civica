//! La pratica di recupero dell'accesso vista dal link dell'avviso ai vecchi amministratori, che
//! possono opporsi. Pubblica.

use chrono::{DateTime, Utc};
use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;

use crate::actions::data::public_access_recoveries as data;
use crate::auth::token_hash;
use crate::error::{AppError, ErrorBody};
use crate::support::time::to_utc;
use crate::tenancy::Tenant;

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
pub async fn show(
    tenant: Tenant,
    Params(token): Params<String>,
) -> laravel::Result<Json<RecoveryNotice>> {
    let row = data::find(tenant.id, token_hash(&token))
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
pub async fn object(tenant: Tenant, Params(token): Params<String>) -> laravel::Result<NoContent> {
    let done = data::object(tenant.id, token_hash(&token)).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
