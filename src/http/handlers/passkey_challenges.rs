//! La sfida che apre la creazione di una passkey per l'account.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::passkeys::{save_challenge, start_registration, webauthn};
use crate::auth::{CurrentAccount, RecentLogin};
use crate::error::ErrorBody;
use crate::http::handlers::passkeys::Ceremony;

/// Inizio della creazione di una passkey per l'account.
#[utoipa::path(post, path = "/auth/passkeys/register/challenge", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Ceremony),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn store(
    state: Inject<AppState>,
    account: CurrentAccount,
    _recent: RecentLogin,
    headers: HeaderMap,
) -> laravel::Result<Json<Ceremony>> {
    let email = crate::models::Account::find_or_fail(account.id)
        .await?
        .email;
    let existing = crate::actions::data::passkeys::credential_ids(account.id).await?;
    let webauthn = webauthn(&headers, &state, &account.tenant.slug)?;
    let (options, registration) = start_registration(&webauthn, account.id, &email, existing)?;
    let ceremony_id = save_challenge(Some(account.id), "register", &registration).await?;
    Ok(Json(Ceremony {
        ceremony_id,
        options,
    }))
}
