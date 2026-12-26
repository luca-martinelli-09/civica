//! Accesso senza password: reimpostazione, link di accesso via email, inviti. Ogni flusso usa un
//! token monouso (`auth_token`, solo hash nel database) spedito per email al dominio dell'ente. Gli
//! handler sono in `password_resets`, `magic_links` e `account_invitations`.

use axum::http::HeaderMap;
use laravel::db::{self, col, values};
use laravel::model::create;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{hash_password, new_token, token_hash};
use crate::error::AppError;
use crate::messages::{NewEmail, enqueue_email};
use crate::models::Account;
use crate::sql::Fetch as _;
use crate::tenancy::{Tenant, origin};

const MIN_PASSWORD_CHARS: usize = 10;
const MAX_PASSWORD_CHARS: usize = 200;
/// bcrypt legge solo i primi 72 byte: oltre, la parte in più non conterebbe.
pub(crate) const MAX_PASSWORD_BYTES: usize = 72;
/// Oltre questo numero di richieste in 15 minuti per lo stesso account non si mandano altre email.
const MAX_REQUESTS: u64 = 3;

#[derive(Clone, Copy)]
pub enum Purpose {
    PasswordReset,
    MagicLink,
    Invite,
    /// La nuova email di accesso, da confermare dal link mandato lì.
    EmailChange,
}

impl Purpose {
    fn code(self) -> &'static str {
        match self {
            Self::PasswordReset => "password_reset",
            Self::MagicLink => "magic_link",
            Self::Invite => "invite",
            Self::EmailChange => "email_change",
        }
    }
    fn ttl_minutes(self) -> i32 {
        match self {
            Self::PasswordReset => 60,
            Self::MagicLink => 15,
            Self::Invite => 7 * 24 * 60,
            Self::EmailChange => 24 * 60,
        }
    }
    /// Pagina del frontend che riceve il token, e modello dell'email (chiavi Fluent).
    fn page_and_template(self) -> (&'static str, &'static str) {
        match self {
            Self::PasswordReset => ("/reimposta-password", "auth-password-reset"),
            Self::MagicLink => ("/accesso", "auth-magic-link"),
            Self::Invite => ("/invito", "auth-invite"),
            Self::EmailChange => ("/conferma-email", "auth-email-change"),
        }
    }
}

/// La nuova password: da 10 a 200 caratteri, e non oltre i 72 byte che bcrypt considera.
pub fn check_password(password: &str) -> Result<(), AppError> {
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(AppError::PasswordTooLong);
    }
    let chars = password.chars().count();
    if (MIN_PASSWORD_CHARS..=MAX_PASSWORD_CHARS).contains(&chars) {
        Ok(())
    } else {
        Err(AppError::PasswordTooShort)
    }
}

pub async fn hash_password_blocking(password: String) -> Result<String, AppError> {
    Ok(hash_password(&password).await?)
}

/// Crea il token (gli altri ancora validi dello stesso tipo smettono di valere) e accoda l'email.
/// `false` se l'account ha già ricevuto troppe email di questo tipo negli ultimi 15 minuti.
pub async fn issue(
    tenant: &Tenant,
    account_id: Uuid,
    purpose: Purpose,
    origin: &str,
) -> Result<bool, AppError> {
    issue_to(tenant, account_id, purpose, origin, None).await
}

/// Come `issue`; con `new_email` il token la porta e il link parte verso di lei (cambio dell'email
/// di accesso), altrimenti verso l'email dell'account.
pub async fn issue_to(
    tenant: &Tenant,
    account_id: Uuid,
    purpose: Purpose,
    origin: &str,
    new_email: Option<&str>,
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
            email: new_email,
        })
        .await?;

    let to = recipient(account_id).await?;
    let (page, template) = purpose.page_and_template();
    enqueue_email(NewEmail {
        source: None,
        person_id: Some(to.person_id),
        recipient: new_email.unwrap_or(&to.email),
        template,
        locale: &to.locale,
        payload: json!({
            "name": to.name,
            "tenant": to.tenant,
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

/// Chi riceve le email di un account: persona, email, nome, lingua e nome dell'ente.
pub struct Recipient {
    pub person_id: Uuid,
    pub email: String,
    pub name: String,
    pub locale: String,
    pub tenant: String,
}

pub async fn recipient(account_id: Uuid) -> laravel::Result<Recipient> {
    let (person_id, email, name, locale, tenant): (Uuid, String, String, String, String) =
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
    Ok(Recipient {
        person_id,
        email,
        name,
        locale,
        tenant,
    })
}

/// Un avviso all'email dell'account (password cambiata, email di accesso in cambio): nessun link.
pub async fn notify(
    account_id: Uuid,
    template: &str,
    extra: serde_json::Value,
) -> Result<(), AppError> {
    let to = recipient(account_id).await?;
    let mut payload = json!({ "name": to.name, "tenant": to.tenant });
    if let (Some(p), Some(e)) = (payload.as_object_mut(), extra.as_object()) {
        p.extend(e.clone());
    }
    enqueue_email(NewEmail {
        source: None,
        person_id: Some(to.person_id),
        recipient: &to.email,
        template,
        locale: &to.locale,
        payload,
    })
    .await?;
    Ok(())
}

/// Usa il token: valido una sola volta, entro la scadenza. Restituisce l'account.
pub async fn consume(token: &str, purpose: Purpose) -> Result<Uuid, AppError> {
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

/// Più di quanto serve a preparare un'email.
const ANSWER_AFTER: std::time::Duration = std::time::Duration::from_millis(200);

/// Richiesta di un'email (reimpostazione o link di accesso) per un account attivo. Risponde sempre
/// 204: la risposta non rivela quali email hanno un account.
pub async fn request_email(
    state: &AppState,
    tenant: &Tenant,
    headers: &HeaderMap,
    email: &str,
    purpose: Purpose,
) -> Result<(), AppError> {
    // la risposta arriva sempre dopo lo stesso tempo, o la sua durata direbbe chi ha un account
    let answer_at = tokio::time::Instant::now() + ANSWER_AFTER;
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
    tokio::time::sleep_until(answer_at).await;
    Ok(())
}

/// Invita la persona (l'account nasce se manca) con un link per scegliere la password; un account
/// già attivo resta com'è. Per il recupero dell'accesso dalla console.
pub async fn invite_person(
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
    // `issue` chiude l'invito di prima e conta le email mandate da poco: qui si arriva anche senza accesso
    issue(tenant, account_id, Purpose::Invite, origin).await?;
    Ok(account_id)
}

pub async fn account_of(person_id: Uuid) -> laravel::Result<Option<Account>> {
    Account::query()
        .filter(Account::person_id.eq(person_id))
        .first()
        .await
}

/// L'account nuovo di una persona invitata.
pub async fn invited(person_id: Uuid, email: &str) -> laravel::Result<Uuid> {
    Ok(create!(Account {
        person_id: person_id,
        email: email,
        status: "invited",
    })
    .await?
    .id)
}

pub async fn forget_invites(account_id: Uuid) -> laravel::Result<u64> {
    db::table("auth_token")
        .filter(col("account_id").eq(account_id) & col("purpose").eq("invite"))
        .delete()
        .await
}

/// Link di accesso a chi ha già un account attivo e prova a registrarsi di nuovo.
pub async fn remind(tenant: &Tenant, account_id: Uuid, origin: &str) -> Result<(), AppError> {
    issue(tenant, account_id, Purpose::MagicLink, origin).await?;
    Ok(())
}
