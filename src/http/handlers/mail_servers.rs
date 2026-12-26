//! Il server di posta e il mittente dell'ente, al posto di quelli dell'installazione.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::mail::Address;
use laravel::prelude::Inject;
use serde::Serialize;

use crate::AppState;
use crate::actions::mail_server::{Sender, save, sender, slug_and_reply_to};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::MailServer;
use crate::permissions::ROLE_MANAGE;
use crate::smtp::{Encryption, Server};

// Il permesso è `role.manage` e non `structure.manage`: dal server passano i link di accesso e di
// recupero password di tutti, quindi lo imposta solo chi può già dare qualsiasi ruolo.

#[derive(Serialize, utoipa::ToSchema)]
pub struct MailServerSettings {
    /// Assente = le email partono dal server dell'installazione.
    pub server: Option<MailServerView>,
    /// Il mittente dell'installazione, es. `Civica <noreply@esempio.it>`.
    pub default_from: String,
    /// A chi arrivano le risposte; assente = al mittente.
    pub reply_to: Option<String>,
}

/// Il server dell'ente; la password non si rilegge.
#[derive(Serialize, utoipa::ToSchema)]
pub struct MailServerView {
    pub host: String,
    pub port: i32,
    pub encryption: String,
    pub username: Option<String>,
    pub from_address: String,
    pub from_name: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MailServerInput {
    /// Es. `smtp.esempio.it`.
    pub host: String,
    pub port: u16,
    /// `tls` (di solito porta 465), `starttls` (587) o `none` (solo senza nome utente).
    pub encryption: String,
    /// Assente = il server non chiede l'accesso.
    #[serde(default)]
    pub username: Option<String>,
    /// Assente = resta quella salvata, se server e nome utente non cambiano.
    #[serde(default)]
    pub password: Option<String>,
    pub from_address: String,
    pub from_name: String,
}

/// Da dove partono le email dell'ente. Permesso `role.manage`.
#[utoipa::path(get, path = "/mail-server", tag = "structure", security(("session" = [])),
    responses((status = 200, body = MailServerSettings), (status = 403, body = ErrorBody)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<MailServerSettings>> {
    current.require(ROLE_MANAGE).await?;
    let server = MailServer::query().first().await?.map(|s| MailServerView {
        host: s.host,
        port: s.port,
        encryption: s.encryption,
        username: s.username,
        from_address: s.from_address,
        from_name: s.from_name,
    });
    Ok(Json(MailServerSettings {
        server,
        default_from: laravel::config().mail.from.to_string(),
        reply_to: slug_and_reply_to(current.tenant.id).await?.1,
    }))
}

fn filled(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.trim().is_empty())
}

/// Imposta server e mittente dell'ente, dopo aver provato il collegamento. Permesso `role.manage`.
#[utoipa::path(put, path = "/mail-server", tag = "structure", request_body = MailServerInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`mail_server.invalid` (con `detail`): dati non validi o server che non risponde; `contact.email_invalid`"),
              (status = 403, body = ErrorBody)))]
pub async fn update(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(input): Valid<MailServerInput>,
) -> laravel::Result<NoContent> {
    current.require(ROLE_MANAGE).await?;
    let invalid = |d: &str| AppError::MailServerInvalid(d.into());
    let host = input.host.trim().to_lowercase();
    if host.is_empty() || host.contains(|c: char| c.is_whitespace() || "/@".contains(c)) {
        return Err(invalid("server: solo il nome, es. smtp.esempio.it").into());
    }
    if input.port == 0 {
        return Err(invalid("porta").into());
    }
    let encryption = Encryption::parse(&input.encryption).ok_or_else(|| invalid("cifratura"))?;
    let username = filled(input.username).map(|u| u.trim().to_owned());
    let password = match (&username, filled(input.password)) {
        (None, _) => None,
        (Some(_), Some(password)) => Some(password),
        // la password salvata non va a un altro server: chi cambia server la riscrive
        (Some(_), None) => sender(&state)
            .await?
            .filter(|s| s.server.host == host && s.server.username == username)
            .and_then(|s| s.server.password),
    };
    if username.is_some() && password.is_none() {
        return Err(invalid("serve la password del server").into());
    }
    if encryption == Encryption::None && username.is_some() && !state.webhook_allow_private {
        return Err(invalid("senza cifratura la password viaggerebbe in chiaro").into());
    }
    let from_address = input.from_address.trim().to_lowercase();
    if !crate::smtp::valid_address(&from_address) {
        return Err(AppError::ContactEmailInvalid.into());
    }
    let from_name = input.from_name.trim();
    if from_name.is_empty()
        || from_name.chars().count() > 100
        || from_name.contains(char::is_control)
    {
        return Err(invalid("nome del mittente: da 1 a 100 caratteri").into());
    }
    let sender = Sender {
        server: Server {
            host,
            port: input.port,
            encryption,
            username,
            password,
        },
        from: Address::new(from_address).with_name(from_name),
    };
    let _turn = crate::guard::slow_turn()?;
    sender
        .server
        .check()
        .await
        .map_err(AppError::MailServerInvalid)?;
    save(&state, current.tenant.id, &sender).await?;
    Ok(NoContent)
}

/// Toglie server e mittente dell'ente: le email tornano a partire da quelli dell'installazione.
/// Permesso `role.manage`.
#[utoipa::path(delete, path = "/mail-server", tag = "structure", security(("session" = [])),
    responses((status = 204), (status = 403, body = ErrorBody)))]
pub async fn destroy(current: CurrentAccount) -> laravel::Result<NoContent> {
    current.require(ROLE_MANAGE).await?;
    MailServer::query().delete().await?;
    Ok(NoContent)
}
