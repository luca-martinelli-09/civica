//! La sfida che apre la creazione di una passkey per l'account.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::passkeys::{save_challenge, webauthn};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::passkeys::Ceremony;

/// Inizio della creazione di una passkey per l'account.
#[utoipa::path(post, path = "/auth/passkeys/register/challenge", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Ceremony),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn store(
    state: Inject<AppState>,
    account: CurrentAccount,
    headers: HeaderMap,
) -> laravel::Result<Json<Ceremony>> {
    let webauthn = webauthn(&headers, &state, &account.tenant)?;
    let email = crate::models::Account::find_or_fail(account.id)
        .await?
        .email;
    let existing = crate::actions::data::passkeys::credential_ids(account.id).await?;
    let (options, registration) = webauthn
        .start_passkey_registration(account.id, &email, &email, Some(existing))
        .map_err(|e| AppError::Internal(format!("WebAuthn: {e}")))?;
    let mut options =
        serde_json::to_value(options).map_err(|e| AppError::Internal(e.to_string()))?;
    // passkey individuabile: all'accesso basta scegliere la passkey, senza scrivere l'email
    options["publicKey"]["authenticatorSelection"]["residentKey"] = "required".into();
    options["publicKey"]["authenticatorSelection"]["requireResidentKey"] = true.into();
    let ceremony_id = save_challenge(Some(account.id), "register", registration).await?;
    Ok(Json(Ceremony {
        ceremony_id,
        options,
    }))
}
