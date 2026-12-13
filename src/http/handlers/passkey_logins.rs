//! Accesso con una passkey: il dispositivo propone le passkey di questo dominio e quella firmata
//! apre la sessione, senza chiedere anche il codice dell'app.

use axum::http::{HeaderMap, StatusCode};
use axum_extra::extract::CookieJar;
use laravel::db::{self, col, values};
use laravel::http::Json;
use laravel::prelude::Inject;
use uuid::Uuid;
use webauthn_rs::prelude::{DiscoverableAuthentication, Passkey, PublicKeyCredential};

use crate::AppState;
use crate::actions::passkeys::{failed, save_challenge, take_challenge, webauthn};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::passkeys::Ceremony;
use crate::models::AccountPasskey;
use crate::tenancy::Tenant;

/// Inizio dell'accesso con una passkey: il dispositivo propone le passkey di questo dominio.
#[utoipa::path(post, path = "/auth/passkeys/login", tag = "auth",
    responses((status = 200, body = Ceremony),
              (status = 404, body = ErrorBody, description = "`tenant.not_found`")))]
pub async fn start(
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LoginFinish {
    pub ceremony_id: Uuid,
    /// Risultato di `navigator.credentials.get()` in JSON (`credential.toJSON()`).
    // si legge come `PublicKeyCredential` nell'handler: non è un tipo di campo di un input
    pub credential: serde_json::Value,
}

/// Fine dell'accesso: la passkey firmata apre la sessione.
#[utoipa::path(post, path = "/auth/passkeys/login/finish", tag = "auth", request_body = LoginFinish,
    responses((status = 204, description = "Accesso riuscito"),
              (status = 400, body = ErrorBody, description = "`auth.passkey_failed`: passkey sconosciuta, revocata o firma non valida")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(req): Valid<LoginFinish>,
) -> laravel::Result<(CookieJar, StatusCode)> {
    // la credenziale si legge prima di tutto, come quando era nel corpo
    let signed: PublicKeyCredential = serde_json::from_value(req.credential)
        .map_err(|e| AppError::RequestInvalid(e.to_string()))?;
    let webauthn = webauthn(&headers, &state, &tenant)?;
    let authentication: DiscoverableAuthentication =
        take_challenge(req.ceremony_id, None, "login").await?;
    let (account_id, credential_id) = webauthn
        .identify_discoverable_authentication(&signed)
        .map_err(failed)?;
    let (passkey_id, credential): (Uuid, serde_json::Value) = db::table("account_passkey as p")
        .join(
            "account as a",
            col("a.tenant_id").eq(col("p.tenant_id")) & col("a.id").eq(col("p.account_id")),
        )
        .select(["p.id", "p.credential"])
        .filter(
            col("p.credential_id").eq(credential_id)
                & col("p.account_id").eq(account_id)
                & col("a.status").eq("active"),
        )
        .first()
        .await?
        .ok_or(AppError::PasskeyFailed)?;
    let mut passkey: Passkey =
        serde_json::from_value(credential).map_err(|e| AppError::Internal(e.to_string()))?;
    let result = webauthn
        .finish_discoverable_authentication_v2(&signed, authentication, &passkey)
        .map_err(failed)?;
    passkey.update_credential(&result);
    AccountPasskey::query()
        .filter(AccountPasskey::id.eq(passkey_id))
        .update_values(values! {
            credential: serde_json::to_value(&passkey).map_err(|e| AppError::Internal(e.to_string()))?,
            last_used_at: db::raw!("now()"),
        })
        .await?;
    crate::auth::log_in(&auth, account_id).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}
