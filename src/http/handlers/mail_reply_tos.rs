//! A chi arrivano le risposte alle email dell'ente. Si legge in `mail_servers::show`.

use crate::http::Valid;
use laravel::http::NoContent;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::ROLE_MANAGE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MailReplyToInput {
    /// Assente = le risposte vanno al mittente.
    #[serde(default)]
    pub address: Option<String>,
}

/// Imposta o toglie l'indirizzo delle risposte (`Reply-To`), col server dell'ente o con quello
/// dell'installazione. Permesso `role.manage`.
#[utoipa::path(put, path = "/mail-server/reply-to", tag = "structure", request_body = MailReplyToInput,
    security(("session" = [])), responses((status = 204),
        (status = 400, body = ErrorBody, description = "`contact.email_invalid`"), (status = 403, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Valid(input): Valid<MailReplyToInput>,
) -> laravel::Result<NoContent> {
    current.require(ROLE_MANAGE).await?;
    let address = input
        .address
        .map(|a| a.trim().to_lowercase())
        .filter(|a| !a.is_empty());
    if let Some(a) = &address
        && !crate::smtp::valid_address(a)
    {
        return Err(AppError::ContactEmailInvalid.into());
    }
    crate::actions::mail_server::set_reply_to(current.tenant.id, address.as_deref()).await?;
    Ok(NoContent)
}
