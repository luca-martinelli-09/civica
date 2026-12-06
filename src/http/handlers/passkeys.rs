//! Le passkey dell'account: elenco, creazione e rimozione. Una passkey chiede sempre la verifica
//! dell'utente sul dispositivo (impronta, PIN), quindi vale già come accesso in due passaggi.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::db::{self, col};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use uuid::Uuid;
use webauthn_rs::prelude::{PasskeyRegistration, RegisterPublicKeyCredential};

use crate::AppState;
use crate::actions::passkeys::{failed, save_challenge, take_challenge, webauthn};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::AccountPasskey;
use crate::sql::Fetch as _;
use crate::support::time::to_utc;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PasskeyInfo {
    pub id: Uuid,
    pub name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: chrono::DateTime<chrono::Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Passkey dell'account.
#[utoipa::path(get, path = "/auth/passkeys", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Vec<PasskeyInfo>),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn index(account: CurrentAccount) -> laravel::Result<Json<Vec<PasskeyInfo>>> {
    let rows = AccountPasskey::query()
        .filter(AccountPasskey::account_id.eq(account.id))
        .order_by("created_at")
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

/// Inizio della creazione di una passkey per l'account.
#[utoipa::path(post, path = "/auth/passkeys/register", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Ceremony),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn start(
    state: Inject<AppState>,
    account: CurrentAccount,
    headers: HeaderMap,
) -> laravel::Result<Json<Ceremony>> {
    let webauthn = webauthn(&headers, &state, &account.tenant)?;
    let email = crate::models::Account::find_or_fail(account.id)
        .await?
        .email;
    let existing: Vec<Vec<u8>> = db::table("account_passkey")
        .filter(col("account_id").eq(account.id))
        .pluck("credential_id")
        .await?;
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
    let webauthn = webauthn(&headers, &state, &account.tenant)?;
    let registration: PasskeyRegistration =
        take_challenge(req.ceremony_id, Some(account.id), "register").await?;
    let passkey = webauthn
        .finish_passkey_registration(&credential, &registration)
        .map_err(failed)?;
    let name: String = req.name.trim().chars().take(60).collect();
    let name = if name.is_empty() {
        "Passkey".into()
    } else {
        name
    };
    // SQL: `on conflict do nothing returning`: una credenziale già registrata non si aggiunge due volte
    let info = crate::sql::query(
        "insert into account_passkey (account_id, credential_id, credential, name) values ($1, $2, $3, $4)
         on conflict (tenant_id, credential_id) do nothing
         returning id, name, created_at, last_used_at",
    )
    .bind(account.id)
    .bind(passkey.cred_id().to_vec())
    .bind(serde_json::to_value(&passkey).map_err(|e| AppError::Internal(e.to_string()))?)
    .bind(name).optional()
    .await?
    .ok_or(AppError::PasskeyFailed)?;
    Ok(Created(info))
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
