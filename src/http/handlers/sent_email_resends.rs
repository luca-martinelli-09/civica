//! «Reinvia»: un'email partita (o fallita, o rimbalzata) di nuovo, allo stesso indirizzo o ad altri.
//! Ogni rinvio è un messaggio nuovo che punta all'originale.
//!
//! - una copia del testo, senza segreti, per le comunicazioni normali;
//! - l'invio di un documento (`document-email`) si rifà dall'origine, col PDF rigenerato (serve
//!   anche `payment.record`, come per inviarlo);
//! - le email con un link che vale una volta (accesso, invito, reimpostazione della password,
//!   gestione della prenotazione, esportazione pronta, recupero dell'accesso) e il riepilogo
//!   serale non si rinviano: `sent_email.not_resendable`, se ne chiede uno nuovo dalla loro pagina.

use crate::http::Valid;
use laravel::db::values;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::document_emails::{DocumentEmailInput, Sendable, send};
use crate::actions::sent_emails::{Resend, resend_mode};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_logged, without_secrets};
use crate::models::{Message, PaymentPolicy};
use crate::permissions::EMAIL_LOG_MANAGE;
use crate::sql::Fetch as _;

/// I destinatari del rinvio, da 1 a 10.
const MAX_RECIPIENTS: usize = 10;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ResendInput {
    /// Gli indirizzi a cui rinviare: lo stesso, un altro o più di uno (al massimo 10).
    pub recipients: Vec<String>,
}

/// Un rinvio fatto.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ResentEmail {
    pub id: Uuid,
    pub recipient: String,
    /// `queued`, o `skipped` se l'indirizzo non riceve email.
    pub status: String,
}

/// Il documento di un invio: dall'origine del messaggio o dal suo registro degli invii.
async fn document(m: &Message) -> Result<Sendable, AppError> {
    let source = match (m.source_type.as_deref(), m.source_id) {
        (Some(t), Some(id)) => Some((t.to_owned(), id)),
        // SQL: il registro degli invii, per i messaggi scritti prima dell'origine
        _ => crate::sql::query(
            "select case when fiscal_document_id is not null then 'fiscal_document' else 'estimate' end,
                    coalesce(fiscal_document_id, estimate_id)
             from document_email where message_id = $1",
        )
        .bind(m.id)
        .optional::<(String, Uuid)>()
        .await?,
    };
    match source {
        Some((t, id)) if t == "fiscal_document" => Ok(Sendable::Fiscal(id)),
        Some((t, id)) if t == "estimate" => Ok(Sendable::Estimate(id)),
        _ => Err(AppError::SentEmailNotResendable),
    }
}

/// Rinvia un'email a uno o più indirizzi. Permesso `email_log.manage` (e `payment.record` per i
/// documenti).
#[utoipa::path(post, path = "/sent-emails/{message}/resend", tag = "settings", params(("message" = Uuid, Path)),
    request_body = ResendInput, security(("session" = [])),
    responses((status = 201, body = Vec<ResentEmail>), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`sent_email.not_resendable`, `contact.email_invalid`, `request.invalid`"),
              (status = 409, body = ErrorBody, description = "`sent_email.status`: ancora in coda, annullata o non partita")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<ResendInput>,
) -> laravel::Result<Created<Vec<ResentEmail>>> {
    current.require(EMAIL_LOG_MANAGE).await?;
    let m = Message::find(id).await?.ok_or(AppError::NotFound)?;
    if !["sent", "failed", "bounced"].contains(&m.status.as_str()) {
        return Err(AppError::SentEmailStatus.into());
    }
    let mode = resend_mode(&m.template);
    if mode == Resend::No {
        return Err(AppError::SentEmailNotResendable.into());
    }
    let mut recipients: Vec<String> = input
        .recipients
        .iter()
        .map(|r| r.trim().to_lowercase())
        .collect();
    recipients.sort();
    recipients.dedup();
    if recipients.is_empty() || recipients.len() > MAX_RECIPIENTS {
        return Err(AppError::RequestInvalid("da 1 a 10 destinatari".into()).into());
    }
    if !recipients
        .iter()
        .all(|r| crate::actions::persons::valid_email(r))
    {
        return Err(AppError::ContactEmailInvalid.into());
    }
    let mut created = vec![];
    for recipient in recipients {
        let (new, queued) = match mode {
            Resend::Document => {
                current.authorize(PaymentPolicy::record, ()).await?;
                let doc = document(&m).await?;
                let text = |k: &str| m.payload[k].as_str().unwrap_or_default().to_owned();
                let sent = send(
                    &state,
                    &current,
                    doc,
                    DocumentEmailInput {
                        recipient: recipient.clone(),
                        subject: text("subject"),
                        body: text("body"),
                    },
                )
                .await?;
                // SQL: il messaggio accodato dall'invio
                let message: Uuid =
                    crate::sql::query("select message_id from document_email where id = $1")
                        .bind(sent.id)
                        .scalar_one()
                        .await?;
                (message, true)
            }
            _ => {
                enqueue_logged(NewEmail {
                    person_id: m.person_id,
                    recipient: &recipient,
                    template: &m.template,
                    locale: &m.locale,
                    payload: without_secrets(&m.payload),
                    source: None,
                })
                .await?
            }
        };
        Message::query()
            .filter(Message::id.eq(new))
            .update_values(values! {
                resent_from_id: id,
                sent_by_account_id: current.id,
                source_type: m.source_type.as_deref(),
                source_id: m.source_id,
            })
            .await?;
        crate::actions::sent_emails::audit(
            current.id,
            "create",
            new,
            json!({"recipient": recipient, "resent_from_id": id}),
        )
        .await?;
        created.push(ResentEmail {
            id: new,
            recipient,
            status: if queued { "queued" } else { "skipped" }.into(),
        });
    }
    Ok(Created(created))
}
