//! Le passkey dell'operatore della console: elenco, creazione, nome e rimozione. Come quelle degli
//! account valgono già come accesso in due passaggi.

use axum::http::HeaderMap;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Inject, Params};
use serde_json::json;
use uuid::Uuid;
use webauthn_rs::prelude::{PasskeyRegistration, RegisterPublicKeyCredential};

use crate::AppState;
use crate::actions::console::record;
use crate::actions::data::passkeys::PasskeyInfo;
use crate::actions::data::platform_passkeys as data;
use crate::actions::passkeys::{failed, from_json, passkey_name, to_json, webauthn};
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::passkeys::{PasskeyRename, RegisterFinish};
use crate::http::handlers::platform_two_factor::ISSUER;

/// Passkey dell'operatore.
#[utoipa::path(get, path = "/platform/passkeys", tag = "platform",
    responses((status = 200, body = Vec<PasskeyInfo>), (status = 401, body = ErrorBody)))]
pub async fn index(operator: Operator) -> laravel::Result<Json<Vec<PasskeyInfo>>> {
    Ok(Json(data::list(operator.id).await?))
}

/// Fine della creazione: la passkey si salva sull'operatore.
#[utoipa::path(post, path = "/platform/passkeys/register/finish", tag = "platform", request_body = RegisterFinish,
    responses((status = 201, body = PasskeyInfo), (status = 401, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`auth.passkey_failed`")))]
pub async fn store(
    state: Inject<AppState>,
    operator: Operator,
    headers: HeaderMap,
    Valid(req): Valid<RegisterFinish>,
) -> laravel::Result<Created<PasskeyInfo>> {
    let credential: RegisterPublicKeyCredential = serde_json::from_value(req.credential)
        .map_err(|e| AppError::RequestInvalid(e.to_string()))?;
    let registration: PasskeyRegistration = from_json(
        data::consume_challenge(req.ceremony_id, Some(operator.id))
            .await?
            .ok_or(AppError::PasskeyFailed)?,
    )?;
    let passkey = webauthn(&headers, &state, ISSUER)?
        .finish_passkey_registration(&credential, &registration)
        .map_err(failed)?;
    let name = passkey_name(&req.name);
    let saved = to_json(&passkey)?;
    let info = crate::sql::savepoint(async || -> Result<PasskeyInfo, AppError> {
        let info = data::insert(operator.id, passkey.cred_id().to_vec(), saved, &name)
            .await?
            .ok_or(AppError::PasskeyFailed)?;
        record(
            &operator,
            "profile.passkey_create",
            Some(("operator", operator.id)),
            json!({ "passkey": info.id, "name": name }),
        )
        .await?;
        Ok(info)
    })
    .await?;
    Ok(Created(info))
}

/// Cambia il nome di una passkey dell'operatore.
#[utoipa::path(put, path = "/platform/passkeys/{passkey}", tag = "platform", params(("passkey" = Uuid, Path)),
    request_body = PasskeyRename,
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update(
    operator: Operator,
    Params(id): Params<Uuid>,
    Valid(req): Valid<PasskeyRename>,
) -> laravel::Result<NoContent> {
    let name = passkey_name(&req.name);
    crate::sql::savepoint(async || -> Result<(), AppError> {
        if data::rename(id, operator.id, &name).await? == 0 {
            return Err(AppError::NotFound);
        }
        record(
            &operator,
            "profile.passkey_update",
            Some(("operator", operator.id)),
            json!({ "passkey": id, "name": name }),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}

/// Rimuove una passkey dell'operatore.
#[utoipa::path(delete, path = "/platform/passkeys/{passkey}", tag = "platform", params(("passkey" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(operator: Operator, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    crate::sql::savepoint(async || -> Result<(), AppError> {
        if data::delete(id, operator.id).await? == 0 {
            return Err(AppError::NotFound);
        }
        record(
            &operator,
            "profile.passkey_delete",
            Some(("operator", operator.id)),
            json!({ "passkey": id }),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}
