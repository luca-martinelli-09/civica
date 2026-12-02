//! Accesso senza password: reimpostazione, link di accesso via email, inviti. Ogni flusso usa un
//! token monouso (`auth_token`, solo hash nel database) spedito per email al dominio dell'ente.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{
    CurrentAccount, hash_password, new_token, session_cookie, start_session, token_hash,
};
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::messages::{NewEmail, enqueue_email};
use crate::permissions::ACCOUNT_INVITE;
use crate::tenancy::Tenant;

const MIN_PASSWORD_CHARS: usize = 10;
const MAX_PASSWORD_CHARS: usize = 200;
/// Oltre questo numero di richieste in 15 minuti per lo stesso account non si mandano altre email.
const MAX_REQUESTS: i64 = 3;

#[derive(Clone, Copy)]
enum Purpose {
    PasswordReset,
    MagicLink,
    Invite,
}

impl Purpose {
    fn code(self) -> &'static str {
        match self {
            Self::PasswordReset => "password_reset",
            Self::MagicLink => "magic_link",
            Self::Invite => "invite",
        }
    }
    fn ttl_minutes(self) -> i32 {
        match self {
            Self::PasswordReset => 60,
            Self::MagicLink => 15,
            Self::Invite => 7 * 24 * 60,
        }
    }
    /// Pagina del frontend che riceve il token, e modello dell'email (chiavi Fluent).
    fn page_and_template(self) -> (&'static str, &'static str) {
        match self {
            Self::PasswordReset => ("/reimposta-password", "auth-password-reset"),
            Self::MagicLink => ("/accesso", "auth-magic-link"),
            Self::Invite => ("/invito", "auth-invite"),
        }
    }
}

/// Origine della richiesta (`https://ente.esempio.it`): l'Host è già stato verificato come dominio
/// dell'ente dalla risoluzione dell'ente, quindi i link non possono puntare altrove.
pub(crate) fn origin(headers: &HeaderMap, secure: bool) -> String {
    let host = crate::tenancy::link_host(headers);
    format!("{}://{host}", if secure { "https" } else { "http" })
}

fn check_password(password: &str) -> Result<(), AppError> {
    let chars = password.chars().count();
    if (MIN_PASSWORD_CHARS..=MAX_PASSWORD_CHARS).contains(&chars) {
        Ok(())
    } else {
        Err(AppError::PasswordTooShort)
    }
}

async fn hash_password_blocking(password: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

/// Crea il token (gli altri ancora validi dello stesso tipo smettono di valere) e accoda l'email.
/// `false` se l'account ha già ricevuto troppe email di questo tipo negli ultimi 15 minuti.
async fn issue(
    tenant: &Tenant,
    account_id: Uuid,
    purpose: Purpose,
    origin: &str,
) -> Result<bool, AppError> {
    let recent: i64 = crate::sql::query(
        "select count(*) from auth_token where account_id = $1 and purpose = $2 and created_at > now() - interval '15 minutes'",
    )
    .bind(account_id)
    .bind(purpose.code()).scalar_one()
    .await?;
    if recent >= MAX_REQUESTS {
        return Ok(false);
    }
    crate::sql::query("update auth_token set used_at = now() where account_id = $1 and purpose = $2 and used_at is null")
        .bind(account_id)
        .bind(purpose.code()).exec()
        .await?;
    let token = new_token();
    crate::sql::query(
        "insert into auth_token (account_id, purpose, token_hash, expires_at)
         values ($1, $2, $3, now() + make_interval(mins => $4))",
    )
    .bind(account_id)
    .bind(purpose.code())
    .bind(token_hash(&token))
    .bind(purpose.ttl_minutes())
    .exec()
    .await?;

    let (person_id, email, name, locale, tenant_name): (Uuid, String, String, String, String) = crate::sql::query(
        "select p.id, a.email, p.first_name, coalesce(a.locale, p.preferred_locale, t.default_locale), t.name
         from account a
         join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
         join platform.tenant t on t.id = a.tenant_id
         where a.id = $1",
    )
    .bind(account_id).one()
    .await?;
    let (page, template) = purpose.page_and_template();
    enqueue_email(NewEmail {
        person_id: Some(person_id),
        recipient: &email,
        template,
        locale: &locale,
        payload: json!({
            "name": name,
            "tenant": tenant_name,
            "secret_link": format!("{origin}{page}?token={token}"),
        }),
    })
    .await?;
    tracing::debug!(
        tenant = tenant.slug,
        purpose = purpose.code(),
        "token emesso"
    );
    Ok(true)
}

/// Usa il token: valido una sola volta, entro la scadenza. Restituisce l'account.
async fn consume(token: &str, purpose: Purpose) -> Result<Uuid, AppError> {
    crate::sql::query(
        "update auth_token set used_at = now()
         where token_hash = $1 and purpose = $2 and used_at is null and expires_at > now()
         returning account_id",
    )
    .bind(token_hash(token))
    .bind(purpose.code())
    .scalar_optional()
    .await?
    .ok_or(AppError::TokenInvalid)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct EmailRequest {
    pub email: String,
}

/// Richiesta di un'email (reimpostazione o link di accesso) per un account attivo. Risponde sempre
/// 204: la risposta non rivela quali email hanno un account.
async fn request_email(
    state: &AppState,
    tenant: &Tenant,
    headers: &HeaderMap,
    email: &str,
    purpose: Purpose,
) -> Result<StatusCode, AppError> {
    let account: Option<Uuid> = crate::sql::query(
        "select id from account where lower(email) = lower($1) and status = 'active'",
    )
    .bind(email.trim())
    .scalar_optional()
    .await?;
    if let Some(account_id) = account {
        issue(
            tenant,
            account_id,
            purpose,
            &origin(headers, state.secure_cookies),
        )
        .await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Chiede l'email per reimpostare la password (link valido un'ora).
#[utoipa::path(post, path = "/auth/password-reset", tag = "auth", request_body = EmailRequest,
    responses((status = 204, description = "Richiesta presa in carico (anche se l'email non ha un account)")))]
pub async fn password_reset_request(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Json(req): Json<EmailRequest>,
) -> Result<StatusCode, AppError> {
    request_email(
        &state,
        &tenant,
        &headers,
        &req.email,
        Purpose::PasswordReset,
    )
    .await
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NewPasswordRequest {
    pub token: String,
    /// Da 10 a 200 caratteri.
    pub password: String,
}

/// Imposta la nuova password con il token ricevuto per email; chiude tutte le sessioni dell'account.
#[utoipa::path(post, path = "/auth/password-reset/confirm", tag = "auth", request_body = NewPasswordRequest,
    responses((status = 204, description = "Password cambiata: accedere di nuovo"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`, `auth.password_too_short`")))]
pub async fn password_reset_confirm(
    _tenant: Tenant,
    Json(req): Json<NewPasswordRequest>,
) -> Result<StatusCode, AppError> {
    check_password(&req.password)?;
    let hash = hash_password_blocking(req.password).await?;
    let account_id = consume(&req.token, Purpose::PasswordReset).await?;
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account_id.to_string())
        .exec()
        .await?;
    let updated = crate::sql::query(
        "update account set password_hash = $2, email_verified_at = coalesce(email_verified_at, now())
         where id = $1 and status = 'active'",
    )
    .bind(account_id)
    .bind(hash).exec()
    .await?;
    if updated == 0 {
        return Err(AppError::TokenInvalid);
    }
    // chi cambia la password per un'intrusione la chiude tutta: sessioni, passkey e app collegate
    // (MCP) che qualcuno può aver aggiunto con una sessione rubata; si riaggiungono dopo l'accesso
    crate::sql::query("delete from session where account_id = $1")
        .bind(account_id)
        .exec()
        .await?;
    crate::sql::query("delete from account_passkey where account_id = $1")
        .bind(account_id)
        .exec()
        .await?;
    crate::sql::query(
        "update oauth_grant set revoked_at = now() where account_id = $1 and revoked_at is null",
    )
    .bind(account_id)
    .exec()
    .await?;
    crate::sql::query(
        "delete from login_attempt where email = (select lower(email) from account where id = $1)",
    )
    .bind(account_id)
    .exec()
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Chiede un link di accesso via email (valido 15 minuti, una sola volta).
#[utoipa::path(post, path = "/auth/magic-link", tag = "auth", request_body = EmailRequest,
    responses((status = 204, description = "Richiesta presa in carico (anche se l'email non ha un account)")))]
pub async fn magic_link_request(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Json(req): Json<EmailRequest>,
) -> Result<StatusCode, AppError> {
    request_email(&state, &tenant, &headers, &req.email, Purpose::MagicLink).await
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TokenRequest {
    pub token: String,
}

/// Entra con il link ricevuto per email: apre la sessione.
#[utoipa::path(post, path = "/auth/magic-link/confirm", tag = "auth", request_body = TokenRequest,
    responses((status = 204, description = "Accesso riuscito, cookie di sessione impostato"),
              (status = 202, body = crate::auth::SecondStep, description = "Link valido: serve il codice della verifica in due passaggi"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn magic_link_confirm(
    State(state): State<AppState>,
    _tenant: Tenant,
    jar: CookieJar,
    Json(req): Json<TokenRequest>,
) -> Result<crate::auth::LoginOutcome, AppError> {
    let account_id = consume(&req.token, Purpose::MagicLink).await?;
    let active: bool = crate::sql::query(
        "update account set email_verified_at = coalesce(email_verified_at, now())
         where id = $1 and status = 'active' returning true",
    )
    .bind(account_id)
    .scalar_optional()
    .await?
    .unwrap_or(false);
    if !active {
        return Err(AppError::TokenInvalid);
    }
    // il link prova solo la casella di posta: con la verifica in due passaggi serve anche il codice
    let two_factor: bool =
        crate::sql::query("select totp_enabled_at is not null from account where id = $1")
            .bind(account_id)
            .scalar_one()
            .await?;
    if two_factor {
        let challenge = crate::twofa::start_challenge(account_id).await?;
        return Ok(crate::auth::LoginOutcome::SecondStep(Json(
            crate::auth::SecondStep { challenge },
        )));
    }
    let session = start_session(account_id).await?;
    Ok(crate::auth::LoginOutcome::Session(
        jar.add(session_cookie(&state, session)),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct InvitationRequest {
    /// Persona dell'ente a cui dare un account; deve avere un'email.
    pub person_id: Uuid,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Invitation {
    pub account_id: Uuid,
}

/// Invita una persona: crea l'account (se manca) e le manda il link per scegliere la password,
/// valido 7 giorni. Un nuovo invito sostituisce il precedente. Permesso `account.invite`.
#[utoipa::path(post, path = "/accounts/invitations", tag = "accounts", request_body = InvitationRequest,
    security(("session" = [])),
    responses((status = 201, body = Invitation),
              (status = 400, body = ErrorBody, description = "`person.without_email`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`: persona inesistente"),
              (status = 409, body = ErrorBody, description = "`account.already_active`")))]
pub async fn invite(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Json(req): Json<InvitationRequest>,
) -> Result<(StatusCode, Json<Invitation>), AppError> {
    current.require(ACCOUNT_INVITE).await?;
    let email: Option<String> = crate::sql::query("select email from person where id = $1")
        .bind(req.person_id)
        .scalar_optional()
        .await?
        .ok_or(AppError::NotFound)?;
    let email = email
        .filter(|e| !e.trim().is_empty())
        .ok_or(AppError::PersonWithoutEmail)?;
    let existing: Option<(Uuid, String)> =
        crate::sql::query("select id, status from account where person_id = $1")
            .bind(req.person_id)
            .optional()
            .await?;
    let account_id = match existing {
        Some((_, status)) if status != "invited" => return Err(AppError::AccountAlreadyActive),
        Some((id, _)) => id,
        None => crate::sql::query("insert into account (person_id, email, status) values ($1, $2, 'invited') returning id")
            .bind(req.person_id)
            .bind(email.trim()).scalar_one()
            .await?,
    };
    // l'invito parte sempre: è un'azione esplicita della segreteria
    crate::sql::query("delete from auth_token where account_id = $1 and purpose = 'invite'")
        .bind(account_id)
        .exec()
        .await?;
    issue(
        &current.tenant,
        account_id,
        Purpose::Invite,
        &origin(&headers, state.secure_cookies),
    )
    .await?;
    events::emit(
        "account.invited",
        "account",
        account_id,
        json!({ "person_id": req.person_id }),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(Invitation { account_id })))
}

/// Invita la persona (l'account nasce se manca) con un link per scegliere la password; un account
/// già attivo resta com'è. Per il recupero dell'accesso dalla console.
pub(crate) async fn invite_person(
    tenant: &Tenant,
    person_id: Uuid,
    email: &str,
    origin: &str,
) -> Result<Uuid, AppError> {
    let existing: Option<(Uuid, String)> =
        crate::sql::query("select id, status from account where person_id = $1")
            .bind(person_id)
            .optional()
            .await?;
    let account_id = match existing {
        Some((id, status)) if status != "invited" => return Ok(id),
        Some((id, _)) => id,
        None => crate::sql::query("insert into account (person_id, email, status) values ($1, $2, 'invited') returning id")
            .bind(person_id)
            .bind(email).scalar_one()
            .await?,
    };
    crate::sql::query("delete from auth_token where account_id = $1 and purpose = 'invite'")
        .bind(account_id)
        .exec()
        .await?;
    issue(tenant, account_id, Purpose::Invite, origin).await?;
    Ok(account_id)
}

/// Link di accesso a chi ha già un account attivo e prova a registrarsi di nuovo.
pub(crate) async fn remind(
    tenant: &Tenant,
    account_id: Uuid,
    origin: &str,
) -> Result<(), AppError> {
    issue(tenant, account_id, Purpose::MagicLink, origin).await?;
    Ok(())
}

/// Accetta l'invito scegliendo la password: l'account diventa attivo e si entra subito.
#[utoipa::path(post, path = "/auth/invitation/accept", tag = "auth", request_body = NewPasswordRequest,
    responses((status = 204, description = "Account attivo, cookie di sessione impostato"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`, `auth.password_too_short`")))]
pub async fn invitation_accept(
    State(state): State<AppState>,
    _tenant: Tenant,
    jar: CookieJar,
    Json(req): Json<NewPasswordRequest>,
) -> Result<(CookieJar, StatusCode), AppError> {
    check_password(&req.password)?;
    let hash = hash_password_blocking(req.password).await?;
    let account_id = consume(&req.token, Purpose::Invite).await?;
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account_id.to_string())
        .exec()
        .await?;
    let activated = crate::sql::query(
        "update account set password_hash = $2, status = 'active', email_verified_at = now()
         where id = $1 and status = 'invited'",
    )
    .bind(account_id)
    .bind(hash)
    .exec()
    .await?;
    if activated == 0 {
        return Err(AppError::TokenInvalid);
    }
    events::emit("account.activated", "account", account_id, json!({})).await?;
    let session = start_session(account_id).await?;
    Ok((
        jar.add(session_cookie(&state, session)),
        StatusCode::NO_CONTENT,
    ))
}
