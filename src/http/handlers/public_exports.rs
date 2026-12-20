//! Il file di un'esportazione programmata dal link dell'email, senza accesso.

use axum::response::Response;
use laravel::db;
use laravel::prelude::Params;

use crate::actions::exports::{done_file, file};
use crate::auth::token_hash;
use crate::error::ErrorBody;
use crate::models::ExportRun as Run;

/// Il file dal link dell'email, finché il token non scade. Pubblica, senza accesso.
#[utoipa::path(get, path = "/public/exports/{token}", tag = "public", params(("token" = String, Path)),
    responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn show(
    tenant: crate::tenancy::Tenant,
    Params(token): Params<String>,
) -> laravel::Result<Response> {
    // la scadenza sull'ora del database
    let (name, kind, data) = done_file(
        tenant.id,
        Run::trigger.eq("schedule")
            & Run::token_hash.eq(token_hash(&token))
            & db::raw!("expires_at > now()"),
    )
    .await?;
    Ok(file(name, kind, data))
}
