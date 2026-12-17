//! La sfida per l'accesso con una passkey: il dispositivo propone le passkey di questo dominio.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::passkeys::{save_challenge, start_login, webauthn};
use crate::error::ErrorBody;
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
    let (options, authentication) = start_login(&webauthn(&headers, &state, &tenant.slug)?)?;
    let ceremony_id = save_challenge(None, "login", &authentication).await?;
    Ok(Json(Ceremony {
        ceremony_id,
        options,
    }))
}
