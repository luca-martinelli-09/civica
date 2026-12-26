//! L'email di prova: parte subito, dal server dell'ente o da quello dell'installazione.

use std::time::Duration;

use laravel::http::Json;
use laravel::prelude::Inject;
use serde::Serialize;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::delivery::{TenantEmail, Tracking, deliver};
use crate::error::{AppError, ErrorBody};
use crate::i18n::t;
use crate::models::Account;
use crate::permissions::ROLE_MANAGE;

#[derive(Serialize, utoipa::ToSchema)]
pub struct MailServerTest {
    /// A chi è andata: l'indirizzo con cui si accede.
    pub recipient: String,
}

/// Manda un'email di prova a chi la chiede, al suo indirizzo di accesso. Permesso `role.manage`.
#[utoipa::path(post, path = "/mail-server/tests", tag = "structure", security(("session" = [])),
    responses((status = 200, body = MailServerTest),
              (status = 400, body = ErrorBody, description = "`mail_server.invalid` (con `detail`): il server non l'ha accettata"),
              (status = 403, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
) -> laravel::Result<Json<MailServerTest>> {
    current.require(ROLE_MANAGE).await?;
    let recipient = Account::find_or_fail(current.id).await?.email;
    let locale = &current.tenant.default_locale;
    let args = [("tenant", current.tenant.name.as_str())];
    let (slug, reply_to) =
        crate::actions::mail_server::slug_and_reply_to(current.tenant.id).await?;
    let email = TenantEmail {
        subject: t(locale, "mail-server-test-title", &args),
        text: t(locale, "mail-server-test-text", &args),
        html: None,
        unsubscribe: None,
        attachment: None,
        sender: crate::actions::mail_server::sender(&state).await?,
        reply_to,
        tracking: Some(Tracking {
            tenant: slug,
            template: "mail-server-test".into(),
            id: None,
        }),
    };
    let _turn = crate::guard::slow_turn()?;
    // la richiesta tiene una transazione aperta: non più di mezzo minuto
    tokio::time::timeout(Duration::from_secs(30), deliver(&recipient, email))
        .await
        .map_err(|_| AppError::MailServerInvalid("il server non risponde".into()))?
        .map_err(|e| AppError::MailServerInvalid(e.to_string()))?;
    Ok(Json(MailServerTest { recipient }))
}
