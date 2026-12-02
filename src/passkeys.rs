//! Passkey (WebAuthn): accesso senza password, legato al dominio su cui la passkey è stata creata.
//! Una passkey chiede sempre la verifica dell'utente sul dispositivo (impronta, PIN), quindi vale
//! già come accesso in due passaggi: non chiede anche il codice dell'app.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum_extra::extract::CookieJar;
use laravel::db::{self, col, values};
use laravel::model::create;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use webauthn_rs::prelude::{
    DiscoverableAuthentication, Passkey, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential, Url, Webauthn, WebauthnBuilder,
};

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{AccountPasskey, WebauthnChallenge};
use crate::recovery::origin;
use crate::support::time::to_utc;
use crate::tenancy::{Tenant, host_name};

/// Relying party del dominio della richiesta: ogni ente (e ogni suo dominio) ha le sue passkey.
fn webauthn(headers: &HeaderMap, state: &AppState, tenant: &Tenant) -> Result<Webauthn, AppError> {
    let origin = origin(headers, state.secure_cookies);
    let url = Url::parse(&origin).map_err(|_| AppError::PasskeyFailed)?;
    let rp_id = host_name(url.host_str().unwrap_or_default());
    WebauthnBuilder::new(&rp_id, &url)
        .and_then(|b| b.rp_name(&tenant.slug).build())
        .map_err(|e| AppError::Internal(format!("WebAuthn: {e}")))
}

fn failed<E: std::fmt::Display>(e: E) -> AppError {
    tracing::info!(error = %e, "passkey rifiutata");
    AppError::PasskeyFailed
}

async fn save_challenge(
    account_id: Option<Uuid>,
    purpose: &str,
    state: impl Serialize,
) -> Result<Uuid, AppError> {
    WebauthnChallenge::query()
        .filter(db::raw!("expires_at < now()"))
        .delete()
        .await?;
    let state = serde_json::to_value(state).map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(create!(WebauthnChallenge {
        account_id: account_id,
        purpose: purpose,
        state: state,
    })
    .await?
    .id)
}

/// Lo stato della cerimonia, che si consuma: la stessa sfida non vale due volte.
async fn take_challenge<T: serde::de::DeserializeOwned>(
    id: Uuid,
    account_id: Option<Uuid>,
    purpose: &str,
) -> Result<T, AppError> {
    // SQL: `delete … returning`: la sfida si consuma nella stessa istruzione che la legge
    let state: serde_json::Value = crate::sql::query(
        "delete from webauthn_challenge
         where id = $1 and purpose = $2 and account_id is not distinct from $3 and expires_at > now()
         returning state",
    )
    .bind(id)
    .bind(purpose)
    .bind(account_id).scalar_optional()
    .await?
    .ok_or(AppError::PasskeyFailed)?;
    serde_json::from_value(state).map_err(|e| AppError::Internal(e.to_string()))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PasskeyInfo {
    pub id: Uuid,
    pub name: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Passkey dell'account.
#[utoipa::path(get, path = "/auth/passkeys", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Vec<PasskeyInfo>),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn list(account: CurrentAccount) -> Result<Json<Vec<PasskeyInfo>>, AppError> {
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
pub async fn register_start(
    State(state): State<AppState>,
    account: CurrentAccount,
    headers: HeaderMap,
) -> Result<Json<Ceremony>, AppError> {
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RegisterFinish {
    pub ceremony_id: Uuid,
    /// Nome scelto dall'utente, per riconoscerla nell'elenco (es. "Telefono").
    pub name: String,
    /// Risultato di `navigator.credentials.create()` in JSON (`credential.toJSON()`).
    #[schema(value_type = serde_json::Value)]
    pub credential: RegisterPublicKeyCredential,
}

/// Fine della creazione: la passkey si salva sull'account.
#[utoipa::path(post, path = "/auth/passkeys/register/finish", tag = "auth", security(("session" = [])),
    request_body = RegisterFinish,
    responses((status = 201, body = PasskeyInfo),
              (status = 400, body = ErrorBody, description = "`auth.passkey_failed`"),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn register_finish(
    State(state): State<AppState>,
    account: CurrentAccount,
    headers: HeaderMap,
    Json(req): Json<RegisterFinish>,
) -> Result<(StatusCode, Json<PasskeyInfo>), AppError> {
    let webauthn = webauthn(&headers, &state, &account.tenant)?;
    let registration: PasskeyRegistration =
        take_challenge(req.ceremony_id, Some(account.id), "register").await?;
    let passkey = webauthn
        .finish_passkey_registration(&req.credential, &registration)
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
    Ok((StatusCode::CREATED, Json(info)))
}

/// Rimuove una passkey dell'account.
#[utoipa::path(delete, path = "/auth/passkeys/{passkey}", tag = "auth", security(("session" = [])),
    params(("passkey" = Uuid, Path)),
    responses((status = 204, description = "Passkey rimossa"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn remove(account: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    let removed = AccountPasskey::query()
        .filter(AccountPasskey::id.eq(id) & AccountPasskey::account_id.eq(account.id))
        .delete()
        .await?;
    if removed == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Inizio dell'accesso con una passkey: il dispositivo propone le passkey di questo dominio.
#[utoipa::path(post, path = "/auth/passkeys/login", tag = "auth",
    responses((status = 200, body = Ceremony),
              (status = 404, body = ErrorBody, description = "`tenant.not_found`")))]
pub async fn login_start(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
) -> Result<Json<Ceremony>, AppError> {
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoginFinish {
    pub ceremony_id: Uuid,
    /// Risultato di `navigator.credentials.get()` in JSON (`credential.toJSON()`).
    #[schema(value_type = serde_json::Value)]
    pub credential: PublicKeyCredential,
}

/// Fine dell'accesso: la passkey firmata apre la sessione.
#[utoipa::path(post, path = "/auth/passkeys/login/finish", tag = "auth", request_body = LoginFinish,
    responses((status = 204, description = "Accesso riuscito"),
              (status = 400, body = ErrorBody, description = "`auth.passkey_failed`: passkey sconosciuta, revocata o firma non valida")))]
pub async fn login_finish(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    Json(req): Json<LoginFinish>,
) -> Result<(CookieJar, StatusCode), AppError> {
    let webauthn = webauthn(&headers, &state, &tenant)?;
    let authentication: DiscoverableAuthentication =
        take_challenge(req.ceremony_id, None, "login").await?;
    let (account_id, credential_id) = webauthn
        .identify_discoverable_authentication(&req.credential)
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
        .finish_discoverable_authentication_v2(&req.credential, authentication, &passkey)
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
