//! La sfida per l'accesso con una passkey: il dispositivo propone le passkey di questo dominio.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::passkeys::{save_challenge, webauthn};
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::passkeys::Ceremony;
use crate::tenancy::Tenant;

/// Inizio dell'accesso con una passkey: il dispositivo propone le passkey di questo dominio.
#[utoipa::path(post, path = "/auth/passkeys/login/challenge", tag = "auth",
    responses((status = 200, body = Ceremony),
              (status = 404, body = ErrorBody, description = "`tenant.not_found`")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
) -> laravel::Result<Json<Ceremony>> {
    let webauthn = webauthn(&headers, &state, &tenant)?;
    let (options, authentication) = webauthn
        .start_discoverable_authentication()
        .map_err(|e| AppError::Internal(format!("WebAuthn: {e}")))?;
    let ceremony_id = save_challenge(None, "login", authentication).await?;
    Ok(Json(Ceremony {
        ceremony_id,
        options: serde_json::to_value(options).map_err(|e| AppError::Internal(e.to_string()))?,
    }))
}
