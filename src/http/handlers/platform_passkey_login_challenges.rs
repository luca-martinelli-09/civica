//! La sfida per l'accesso alla console con una passkey.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::data::platform_passkeys as data;
use crate::actions::passkeys::{start_login, to_json, webauthn};
use crate::error::ErrorBody;
use crate::http::handlers::passkeys::Ceremony;
use crate::http::handlers::platform_two_factor::ISSUER;

/// Inizio dell'accesso alla console con una passkey.
#[utoipa::path(post, path = "/platform/passkeys/login/challenge", tag = "platform",
    responses((status = 200, body = Ceremony),
              (status = 429, body = ErrorBody, description = "`rate_limited`")))]
pub async fn store(state: Inject<AppState>, headers: HeaderMap) -> laravel::Result<Json<Ceremony>> {
    let (options, authentication) = start_login(&webauthn(&headers, &state, ISSUER)?)?;
    let ceremony_id = data::insert_challenge(None, to_json(&authentication)?).await?;
    Ok(Json(Ceremony {
        ceremony_id,
        options,
    }))
}
