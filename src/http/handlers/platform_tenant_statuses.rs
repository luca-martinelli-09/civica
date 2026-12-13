//! Lo stato di un ente della piattaforma: attivo o disattivo.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::actions::console::record;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};

use crate::actions::data::platform_tenants::find;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TenantStatusInput {
    /// `active` o `inactive` (sola lettura).
    pub status: String,
}

/// Attiva o disattiva un ente: disattivo, resta consultabile in sola lettura. Non un archiviato,
/// che prima si ripristina.
#[utoipa::path(post, path = "/platform/tenants/{tenant}/status", tag = "platform", params(("tenant" = Uuid, Path)),
    request_body = TenantStatusInput, responses((status = 204), (status = 400, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.archived`")))]
pub async fn store(
    operator: Operator,
    Params(id): Params<Uuid>,
    Valid(s): Valid<TenantStatusInput>,
) -> laravel::Result<NoContent> {
    if !["active", "inactive"].contains(&s.status.as_str()) {
        return Err(AppError::ConsoleInvalid("stato".into()).into());
    }
    let tenant = find(id).await?;
    if tenant.status == "archived" {
        return Err(AppError::ConsoleArchived.into());
    }
    crate::actions::data::platform_tenants::set_status(id, &s.status).await?;
    record(
        &operator,
        "tenant.status",
        Some(("tenant", id)),
        json!({ "before": tenant.status, "after": s.status }),
    )
    .await?;
    Ok(NoContent)
}
