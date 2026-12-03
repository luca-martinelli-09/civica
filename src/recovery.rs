//! Accesso senza password: reimpostazione, link di accesso via email, inviti. Ogni flusso usa un
//! token monouso (`auth_token`, solo hash nel database) spedito per email al dominio dell'ente.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum_extra::extract::CookieJar;
use laravel::db::{self, col, values};
use laravel::model::create;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, hash_password, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{self, Account};
use crate::permissions::ACCOUNT_INVITE;
use crate::tenancy::Tenant;

const MIN_PASSWORD_CHARS: usize = 10;
const MAX_PASSWORD_CHARS: usize = 200;
/// Oltre questo numero di richieste in 15 minuti per lo stesso account non si mandano altre email.
const MAX_REQUESTS: u64 = 3;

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
    Ok(hash_password(&password).await?)
}

/// Crea il token (gli altri ancora validi dello stesso tipo smettono di valere) e accoda l'email.
/// `false` se l'account ha già ricevuto troppe email di questo tipo negli ultimi 15 minuti.
async fn issue(
    tenant: &Tenant,
    account_id: Uuid,
    purpose: Purpose,
    origin: &str,
) -> Result<bool, AppError> {
    let tokens = db::table("auth_token")
        .filter(col("account_id").eq(account_id) & col("purpose").eq(purpose.code()));
    let recent = tokens
        .clone()
        .filter(db::raw!("created_at > now() - interval '15 minutes'"))
        .count()
        .await?;
    if recent >= MAX_REQUESTS {
        return Ok(false);
    }
    tokens
        .filter(col("used_at").is_null())
        .update(values! { used_at: db::raw!("now()") })
        .await?;
    let token = new_token();
    let minutes = purpose.ttl_minutes();
    db::table("auth_token")
        .insert(values! {
            account_id: account_id,
            purpose: purpose.code(),
            token_hash: token_hash(&token),
            expires_at: db::raw!("now() + make_interval(mins => {minutes}::int)"),
        })
        .await?;

    let (person_id, email, name, locale, tenant_name): (Uuid, String, String, String, String) =
        db::table("account as a")
            .join(
                "person as p",
                col("p.tenant_id").eq(col("a.tenant_id")) & col("p.id").eq(col("a.person_id")),
            )
            .join("platform.tenant as t", col("t.id").eq(col("a.tenant_id")))
            .select((
                "p.id",
                "a.email",
                "p.first_name",
                db::raw!("coalesce(a.locale, p.preferred_locale, t.default_locale)")
                    .alias("locale"),
                "t.name",
            ))
            .filter(col("a.id").eq(account_id))
            .sole()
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
    // SQL: `update … returning`: il token si consuma nella stessa istruzione che lo cerca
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
    let email = email.trim();
    let account: Option<Uuid> = db::table("account")
        .filter(db::raw!("lower(email) = lower({email})") & col("status").eq("active"))
        .value("id")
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
    // SQL: `set_config` dell'autore per l'audit
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account_id.to_string())
        .exec()
        .await?;
    let updated = db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("active"))
        .update(values! {
            password_hash: hash,
            email_verified_at: db::raw!("coalesce(email_verified_at, now())"),
        })
        .await?;
    if updated == 0 {
        return Err(AppError::TokenInvalid);
    }
    // chi cambia la password per un'intrusione la chiude tutta: sessioni, passkey e app collegate
    // (MCP) che qualcuno può aver aggiunto con una sessione rubata; si riaggiungono dopo l'accesso
    db::table("sessions")
        .filter(col("user_id").eq(account_id))
        .delete()
        .await?;
    models::AccountPasskey::query()
        .filter(models::AccountPasskey::account_id.eq(account_id))
        .delete()
        .await?;
    db::table("oauth_grant")
        .filter(col("account_id").eq(account_id) & col("revoked_at").is_null())
        .update(values! { revoked_at: db::raw!("now()") })
        .await?;
    let email = db::table("account")
        .select([db::raw!("lower(email)")])
        .filter(col("id").eq(account_id));
    db::table("login_attempt")
        .filter(col("email").eq(email))
        .delete()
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
              (status = 202, body = crate::http::handlers::sessions::SecondStep, description = "Link valido: serve il codice della verifica in due passaggi"),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`")))]
pub async fn magic_link_confirm(
    _tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    Json(req): Json<TokenRequest>,
) -> Result<crate::http::handlers::sessions::LoginOutcome, AppError> {
    let account_id = consume(&req.token, Purpose::MagicLink).await?;
    let active = db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("active"))
        .update(values! { email_verified_at: db::raw!("coalesce(email_verified_at, now())") })
        .await?;
    if active == 0 {
        return Err(AppError::TokenInvalid);
    }
    // il link prova solo la casella di posta: con la verifica in due passaggi serve anche il codice
    let two_factor = Account::find_or_fail(account_id)
        .await?
        .totp_enabled_at
        .is_some();
    if two_factor {
        let challenge = crate::actions::two_factor::start_challenge(account_id).await?;
        return Ok(crate::http::handlers::sessions::LoginOutcome::SecondStep(
            crate::http::handlers::sessions::SecondStep { challenge },
        ));
    }
    crate::auth::log_in(&auth, account_id).await?;
    Ok(crate::http::handlers::sessions::LoginOutcome::Session(jar))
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
    let email = models::Person::find_or_fail(req.person_id)
        .await?
        .email
        .filter(|e| !e.trim().is_empty())
        .ok_or(AppError::PersonWithoutEmail)?;
    let account_id = match account_of(req.person_id).await? {
        Some(account) if account.status != "invited" => return Err(AppError::AccountAlreadyActive),
        Some(account) => account.id,
        None => invited(req.person_id, email.trim()).await?,
    };
    // l'invito parte sempre: è un'azione esplicita della segreteria
    forget_invites(account_id).await?;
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
    let account_id = match account_of(person_id).await? {
        Some(account) if account.status != "invited" => return Ok(account.id),
        Some(account) => account.id,
        None => invited(person_id, email).await?,
    };
    forget_invites(account_id).await?;
    issue(tenant, account_id, Purpose::Invite, origin).await?;
    Ok(account_id)
}

async fn account_of(person_id: Uuid) -> laravel::Result<Option<Account>> {
    Account::query()
        .filter(Account::person_id.eq(person_id))
        .first()
        .await
}

/// L'account nuovo di una persona invitata.
async fn invited(person_id: Uuid, email: &str) -> laravel::Result<Uuid> {
    Ok(create!(Account {
        person_id: person_id,
        email: email,
        status: "invited",
    })
    .await?
    .id)
}

async fn forget_invites(account_id: Uuid) -> laravel::Result<u64> {
    db::table("auth_token")
        .filter(col("account_id").eq(account_id) & col("purpose").eq("invite"))
        .delete()
        .await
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
    _tenant: Tenant,
    auth: laravel::auth::Auth<crate::models::Account>,
    jar: CookieJar,
    Json(req): Json<NewPasswordRequest>,
) -> Result<(CookieJar, StatusCode), AppError> {
    check_password(&req.password)?;
    let hash = hash_password_blocking(req.password).await?;
    let account_id = consume(&req.token, Purpose::Invite).await?;
    // SQL: `set_config` dell'autore per l'audit
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account_id.to_string())
        .exec()
        .await?;
    let activated = db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("invited"))
        .update(values! {
            password_hash: hash,
            status: "active",
            email_verified_at: db::raw!("now()"),
        })
        .await?;
    if activated == 0 {
        return Err(AppError::TokenInvalid);
    }
    events::emit("account.activated", "account", account_id, json!({})).await?;
    crate::auth::log_in(&auth, account_id).await?;
    Ok((jar, StatusCode::NO_CONTENT))
}
