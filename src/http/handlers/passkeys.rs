//! Le passkey dell'account: elenco, creazione, nome e rimozione. Una passkey chiede sempre la verifica
//! dell'utente sul dispositivo (impronta, PIN), quindi vale già come accesso in due passaggi.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::db::values;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use uuid::Uuid;
use webauthn_rs::prelude::{PasskeyRegistration, RegisterPublicKeyCredential};

use crate::AppState;
use crate::actions::passkeys::{failed, passkey_name, take_challenge, to_json, webauthn};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::AccountPasskey;
use crate::support::time::to_utc;

pub use crate::actions::data::passkeys::PasskeyInfo;

/// Passkey dell'account.
#[utoipa::path(get, path = "/auth/passkeys", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Vec<PasskeyInfo>),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn index(account: CurrentAccount) -> laravel::Result<Json<Vec<PasskeyInfo>>> {
    let rows = AccountPasskey::query()
        .filter(AccountPasskey::account_id.eq(account.id))
        .order_by(AccountPasskey::created_at.desc())
        .get()
        .await?;
    Ok(Json(rows.into_iter().map(info).collect()))
}

fn info(p: AccountPasskey) -> PasskeyInfo {
    PasskeyInfo {
        id: p.id,
        name: p.name,
        created_at: to_utc(p.created_at),
        last_used_at: p.last_used_at.map(to_utc),
    }
}

/// Opzioni per `navigator.credentials.create()` / `.get()`, con l'identificativo della cerimonia.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Ceremony {
    pub ceremony_id: Uuid,
    /// `publicKey` va passato a `PublicKeyCredential.parse…OptionsFromJSON()`.
    pub options: serde_json::Value,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RegisterFinish {
    pub ceremony_id: Uuid,
    /// Nome scelto dall'utente, per riconoscerla nell'elenco (es. "Telefono").
    pub name: String,
    /// Risultato di `navigator.credentials.create()` in JSON (`credential.toJSON()`).
    // si legge come `RegisterPublicKeyCredential` nell'handler: non è un tipo di campo di un input
    pub credential: serde_json::Value,
}

/// Fine della creazione: la passkey si salva sull'account.
#[utoipa::path(post, path = "/auth/passkeys/register/finish", tag = "auth", security(("session" = [])),
    request_body = RegisterFinish,
    responses((status = 201, body = PasskeyInfo),
              (status = 400, body = ErrorBody, description = "`auth.passkey_failed`"),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn store(
    state: Inject<AppState>,
    account: CurrentAccount,
    headers: HeaderMap,
    Valid(req): Valid<RegisterFinish>,
) -> laravel::Result<Created<PasskeyInfo>> {
    // la credenziale si legge prima di tutto, come quando era nel corpo
    let credential: RegisterPublicKeyCredential = serde_json::from_value(req.credential)
        .map_err(|e| AppError::RequestInvalid(e.to_string()))?;
    let webauthn = webauthn(&headers, &state, &account.tenant.slug)?;
    let registration: PasskeyRegistration =
        take_challenge(req.ceremony_id, Some(account.id), "register").await?;
    let passkey = webauthn
        .finish_passkey_registration(&credential, &registration)
        .map_err(failed)?;
    let info = crate::actions::data::passkeys::insert(
        account.id,
        passkey.cred_id().to_vec(),
        to_json(&passkey)?,
        passkey_name(&req.name),
    )
    .await?
    .ok_or(AppError::PasskeyFailed)?;
    Ok(Created(info))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PasskeyRename {
    /// Il nuovo nome, al più 60 caratteri.
    pub name: String,
}

/// Cambia il nome di una passkey dell'account.
#[utoipa::path(put, path = "/auth/passkeys/{passkey}", tag = "auth", security(("session" = [])),
    params(("passkey" = Uuid, Path)), request_body = PasskeyRename,
    responses((status = 204, description = "Nome cambiato"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    account: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(req): Valid<PasskeyRename>,
) -> laravel::Result<NoContent> {
    let renamed = AccountPasskey::query()
        .filter(AccountPasskey::id.eq(id) & AccountPasskey::account_id.eq(account.id))
        .update_values(values! { name: passkey_name(&req.name) })
        .await?;
    if renamed == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Rimuove una passkey dell'account.
#[utoipa::path(delete, path = "/auth/passkeys/{passkey}", tag = "auth", security(("session" = [])),
    params(("passkey" = Uuid, Path)),
    responses((status = 204, description = "Passkey rimossa"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    account: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let removed = AccountPasskey::query()
        .filter(AccountPasskey::id.eq(id) & AccountPasskey::account_id.eq(account.id))
        .delete()
        .await?;
    if removed == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
