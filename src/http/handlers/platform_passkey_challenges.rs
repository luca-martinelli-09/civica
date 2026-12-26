//! La sfida che apre la creazione di una passkey per l'operatore della console.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::data::platform_passkeys as data;
use crate::actions::passkeys::{start_registration, to_json, webauthn};
use crate::auth::Operator;
use crate::error::ErrorBody;
use crate::http::handlers::passkeys::Ceremony;
use crate::http::handlers::platform_two_factor::ISSUER;

/// Inizio della creazione di una passkey per l'operatore.
#[utoipa::path(post, path = "/platform/passkeys/register/challenge", tag = "platform",
    responses((status = 200, body = Ceremony), (status = 401, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    operator: Operator,
    headers: HeaderMap,
) -> laravel::Result<Json<Ceremony>> {
    operator.require_recent_login().await?;
    let existing = data::credential_ids(operator.id).await?;
    let (options, registration) = start_registration(
        &webauthn(&headers, &state, ISSUER)?,
        operator.id,
        &operator.email,
        existing,
    )?;
    let ceremony_id = data::insert_challenge(Some(operator.id), to_json(&registration)?).await?;
    Ok(Json(Ceremony {
        ceremony_id,
        options,
    }))
}
