//! Passkey (WebAuthn): accesso senza password, legato al dominio su cui la passkey è stata creata.
//! Una passkey chiede sempre la verifica dell'utente sul dispositivo (impronta, PIN), quindi vale
//! già come accesso in due passaggi: non chiede anche il codice dell'app.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;
use webauthn_rs::prelude::{
    DiscoverableAuthentication, Passkey, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential, Url, Webauthn, WebauthnBuilder,
};

use crate::AppState;
use crate::auth::{CurrentAccount, session_cookie, start_session};
use crate::error::{AppError, ErrorBody};
use crate::recovery::origin;
use crate::tenancy::{Tenant, begin, host_name};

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
    conn: &mut PgConnection,
    account_id: Option<Uuid>,
    purpose: &str,
    state: impl Serialize,
) -> Result<Uuid, AppError> {
    sqlx::query("delete from webauthn_challenge where expires_at < now()")
        .execute(&mut *conn)
        .await?;
    let state = serde_json::to_value(state).map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(sqlx::query_scalar(
        "insert into webauthn_challenge (account_id, purpose, state) values ($1, $2, $3) returning id",
    )
    .bind(account_id)
    .bind(purpose)
    .bind(state)
    .fetch_one(&mut *conn)
    .await?)
}

/// Lo stato della cerimonia, che si consuma: la stessa sfida non vale due volte.
async fn take_challenge<T: serde::de::DeserializeOwned>(
    conn: &mut PgConnection,
    id: Uuid,
    account_id: Option<Uuid>,
    purpose: &str,
) -> Result<T, AppError> {
    let state: serde_json::Value = sqlx::query_scalar(
        "delete from webauthn_challenge
         where id = $1 and purpose = $2 and account_id is not distinct from $3 and expires_at > now()
         returning state",
    )
    .bind(id)
    .bind(purpose)
    .bind(account_id)
    .fetch_optional(&mut *conn)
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
pub async fn list(
    State(state): State<AppState>,
    account: CurrentAccount,
) -> Result<Json<Vec<PasskeyInfo>>, AppError> {
    let mut tx = account.begin(&state.pool).await?;
    let rows = sqlx::query_as(
        "select id, name, created_at, last_used_at from account_passkey
         where account_id = $1 order by created_at",
    )
    .bind(account.id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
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
    let mut tx = account.begin(&state.pool).await?;
    let (email, existing): (String, Vec<Vec<u8>>) = sqlx::query_as(
        "select a.email, coalesce(array_agg(p.credential_id) filter (where p.id is not null), '{}')
         from account a left join account_passkey p on p.tenant_id = a.tenant_id and p.account_id = a.id
         where a.id = $1 group by a.email",
    )
    .bind(account.id)
    .fetch_one(&mut *tx)
    .await?;
    let (options, registration) = webauthn
        .start_passkey_registration(account.id, &email, &email, Some(existing))
        .map_err(|e| AppError::Internal(format!("WebAuthn: {e}")))?;
    let mut options =
        serde_json::to_value(options).map_err(|e| AppError::Internal(e.to_string()))?;
    // passkey individuabile: all'accesso basta scegliere la passkey, senza scrivere l'email
    options["publicKey"]["authenticatorSelection"]["residentKey"] = "required".into();
    options["publicKey"]["authenticatorSelection"]["requireResidentKey"] = true.into();
    let ceremony_id = save_challenge(&mut tx, Some(account.id), "register", registration).await?;
    tx.commit().await?;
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
    let mut tx = account.begin(&state.pool).await?;
    let registration: PasskeyRegistration =
        take_challenge(&mut tx, req.ceremony_id, Some(account.id), "register").await?;
    let passkey = webauthn
        .finish_passkey_registration(&req.credential, &registration)
        .map_err(failed)?;
    let name: String = req.name.trim().chars().take(60).collect();
    let name = if name.is_empty() {
        "Passkey".into()
    } else {
        name
    };
    let info = sqlx::query_as(
        "insert into account_passkey (account_id, credential_id, credential, name) values ($1, $2, $3, $4)
         on conflict (tenant_id, credential_id) do nothing
         returning id, name, created_at, last_used_at",
    )
    .bind(account.id)
    .bind(passkey.cred_id().to_vec())
    .bind(serde_json::to_value(&passkey).map_err(|e| AppError::Internal(e.to_string()))?)
    .bind(name)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::PasskeyFailed)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(info)))
}

/// Rimuove una passkey dell'account.
#[utoipa::path(delete, path = "/auth/passkeys/{id}", tag = "auth", security(("session" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 204, description = "Passkey rimossa"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn remove(
    State(state): State<AppState>,
    account: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = account.begin(&state.pool).await?;
    let removed = sqlx::query("delete from account_passkey where id = $1 and account_id = $2")
        .bind(id)
        .bind(account.id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;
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
    let mut tx = begin(&state.pool, tenant.id).await?;
    let ceremony_id = save_challenge(&mut tx, None, "login", authentication).await?;
    tx.commit().await?;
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
    jar: CookieJar,
    Json(req): Json<LoginFinish>,
) -> Result<(CookieJar, StatusCode), AppError> {
    let webauthn = webauthn(&headers, &state, &tenant)?;
    let mut tx = begin(&state.pool, tenant.id).await?;
    let authentication: DiscoverableAuthentication =
        take_challenge(&mut tx, req.ceremony_id, None, "login").await?;
    let (account_id, credential_id) = webauthn
        .identify_discoverable_authentication(&req.credential)
        .map_err(failed)?;
    let (passkey_id, credential): (Uuid, serde_json::Value) = sqlx::query_as(
        "select p.id, p.credential from account_passkey p
         join account a on a.tenant_id = p.tenant_id and a.id = p.account_id
         where p.credential_id = $1 and p.account_id = $2 and a.status = 'active'",
    )
    .bind(credential_id)
    .bind(account_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::PasskeyFailed)?;
    let mut passkey: Passkey =
        serde_json::from_value(credential).map_err(|e| AppError::Internal(e.to_string()))?;
    let result = webauthn
        .finish_discoverable_authentication_v2(&req.credential, authentication, &passkey)
        .map_err(failed)?;
    passkey.update_credential(&result);
    sqlx::query("update account_passkey set credential = $2, last_used_at = now() where id = $1")
        .bind(passkey_id)
        .bind(serde_json::to_value(&passkey).map_err(|e| AppError::Internal(e.to_string()))?)
        .execute(&mut *tx)
        .await?;
    let token = start_session(&mut tx, account_id).await?;
    tx.commit().await?;
    Ok((
        jar.add(session_cookie(&state, token)),
        StatusCode::NO_CONTENT,
    ))
}
