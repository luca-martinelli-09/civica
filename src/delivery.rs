//! L'invio dei messaggi accodati (job `SendMessage`): si compongono col modello dell'ente e
//! partono come `TenantEmail`, un mailable di Laravel.

use base64::Engine as _;
use laravel::mail::{Attachment, Mailable, Message, SentMessage};
use uuid::Uuid;

use laravel::db::{self, values};

use crate::AppState;
use crate::actions::mail_server::{self, Sender};
use crate::error::AppError;
use crate::messages::{SECRET_PREFIX, render};
use crate::models::Message as Queued;

/// Un'email composta dai modelli dell'ente (MiniJinja nel database), con la disiscrizione in un
/// clic (RFC 8058) per le email facoltative.
pub struct TenantEmail {
    pub subject: String,
    pub text: String,
    pub html: Option<String>,
    pub unsubscribe: Option<String>,
    /// Il PDF di un documento inviato (fattura, nota di credito, preventivo).
    pub attachment: Option<Attachment>,
    /// Server e mittente dell'ente; `None` = quelli dell'installazione.
    pub sender: Option<Sender>,
    /// A chi arrivano le risposte; `None` = al mittente.
    pub reply_to: Option<String>,
    pub tracking: Option<Tracking>,
}

/// Da dove viene un'email, negli header `X-Civica-*`: per ritrovarla dal messaggio ricevuto, senza
/// dati personali.
pub struct Tracking {
    /// Lo slug dell'ente.
    pub tenant: String,
    pub template: String,
    /// La riga del registro «Email inviate», se c'è; è anche la prima parte del `Message-ID`.
    pub id: Option<Uuid>,
}

/// La chiave del payload col PDF allegato, in base64: un segreto, tolto dopo l'invio.
pub const ATTACHMENT: &str = "secret_attachment";
/// La chiave del payload col nome del file allegato.
pub const ATTACHMENT_NAME: &str = "attachment_name";

impl Mailable for TenantEmail {
    fn build(&self) -> laravel::Result<Message> {
        let mut message = Message::new()
            .subject(self.subject.as_str())
            .text(self.text.as_str());
        if let Some(html) = &self.html {
            message = message.html(html.as_str());
        }
        if let Some(file) = &self.attachment {
            message = message.attach(file.clone());
        }
        if let Some(sender) = &self.sender {
            message = message
                .from(sender.from.clone())
                .with(sender.server.clone());
        }
        if let Some(address) = &self.reply_to {
            message = message.reply_to(address.as_str());
        }
        if let Some(t) = &self.tracking {
            message = message
                .header("X-Civica-Tenant", t.tenant.as_str())
                .header("X-Civica-Template", t.template.as_str());
            if let Some(id) = t.id {
                message = message.header(crate::smtp::EMAIL_ID, id.to_string());
            }
        }
        if let Some(url) = &self.unsubscribe {
            message = message
                .header("List-Unsubscribe", format!("<{url}>"))
                .header("List-Unsubscribe-Post", "List-Unsubscribe=One-Click");
        }
        Ok(message)
    }
}

/// Manda l'email dal server dell'ente, se ne ha uno, o da quello dell'installazione.
pub async fn deliver(recipient: &str, email: TenantEmail) -> laravel::Result<SentMessage> {
    let mut mail = laravel::mail::to(recipient);
    if email.sender.is_some() {
        mail = mail.mailer(crate::smtp::TENANT_MAILER);
    }
    mail.send(email).await
}

/// I provider per il controllo degli incassi online, con le chiavi di ogni entità.
pub fn providers(
    state: &AppState,
) -> Vec<std::sync::Arc<dyn crate::actions::providers::PaymentProvider>> {
    vec![
        std::sync::Arc::new(crate::actions::stripe::StripeProvider(state.clone())),
        std::sync::Arc::new(crate::actions::paypal::PaypalProvider(state.clone())),
    ]
}

/// Invia un messaggio in coda, se è ancora da inviare (un tentativo precedente può averlo fatto, o
/// l'hanno annullato). Ogni tentativo si conta, con l'oggetto composto e l'errore se non parte.
pub async fn send_message(tenant: Uuid, id: Uuid) -> laravel::Result<()> {
    enum Delivery {
        Telegram {
            chat: String,
            token: String,
            text: String,
        },
        Email {
            recipient: String,
            mail: Box<TenantEmail>,
        },
    }
    let composed = crate::tenancy::run(tenant, async || -> laravel::Result<_> {
        let Queued {
            channel,
            person_id,
            recipient,
            template,
            locale,
            payload,
            status,
            ..
        } = Queued::find_or_fail(id).await?;
        if status != "queued" {
            return Ok(None);
        }
        let mut skip = crate::messages::skip_reason(person_id,&template,&recipient).await?;
        if channel == "telegram" {
            // Si conferma la stessa chat alla consegna e si usa il testo di sistema.
            let mut bot = None;
            if let Some(person) = person_id
                && crate::actions::telegram::notification(&template,&payload)
                && let Some((chat,key)) = crate::actions::telegram::verified_chat(person).await?
                && chat == recipient
            {
                bot = Some(key);
            }
            if let Some(token) = bot && skip.is_none() {
                let (subject,body) = render(&template,&locale,&payload);
                let text = if template=="enrollments-digest" {subject.clone()} else {format!("{subject}\n\n{body}")};
                Queued::query().filter(Queued::id.eq(id)).update_values(values! {
                    attempts: db::raw!("attempts + 1"), last_attempt_at: db::raw!("now()"), subject:subject.as_str()
                }).await?;
                return Ok(Some(Delivery::Telegram{chat:recipient, token, text}));
            }
            skip.get_or_insert("opt_out");
        } else if let Some(person) = person_id
            && skip.is_none() && crate::actions::telegram::notification(&template,&payload)
            && !crate::actions::telegram::channels(person).await?.0 {
                skip = Some("opt_out");
        }
        if let Some(reason) = skip {
            Queued::query().filter(Queued::id.eq(id) & Queued::status.eq("queued")).update_values(values! {
                status:"skipped",skip_reason:reason,payload:crate::messages::without_secrets(&payload)
            }).await?;
            return Ok(None);
        }
    if channel != "email" {
        return Err(laravel::Error::msg(format!(
            "canale non ancora supportato: {channel}"
        )));
    }
        // in HTML col template e il modello dell'ente; se qualcosa non si compone parte il testo di sistema
        let (subject, text, html) =
            match crate::actions::emails::compose(&template, &locale, &payload, None).await {
                Ok(c) => (c.subject, c.text, Some(c.html)),
                Err(e) => {
                    tracing::warn!(error = %e, template, "email senza HTML");
                    let (subject, body) = render(&template, &locale, &payload);
                    (subject, body, None)
                }
            };
        Queued::query()
            .filter(Queued::id.eq(id))
            .update_values(values! {
                attempts: db::raw!("attempts + 1"),
                last_attempt_at: db::raw!("now()"),
                subject: subject.as_str(),
            })
            .await?;
        let state = laravel::resolve::<AppState>().await?;
        let sender = mail_server::sender(&state).await?;
        let (slug, reply_to) = mail_server::slug_and_reply_to(tenant).await?;
        let tracking = Tracking {
            tenant: slug,
            template,
            id: Some(id),
        };
    // la pagina della disiscrizione nel corpo, l'API in un clic nell'intestazione
    let unsubscribe = payload["secret_unsubscribe"]
        .as_str()
        .map(|page| page.replace("/disiscrizione/", "/api/public/unsubscribe/"));
    let attachment = match payload[ATTACHMENT].as_str() {
        Some(encoded) => Some(
            Attachment::from_bytes(
                base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|e| laravel::Error::msg(e.to_string()))?,
                payload[ATTACHMENT_NAME]
                    .as_str()
                    .unwrap_or("documento.pdf")
                    .to_owned(),
            )
            .content_type("application/pdf"),
        ),
        None => None,
    };
        Ok(Some(Delivery::Email {recipient, mail:Box::new(TenantEmail {
            subject,text,html,unsubscribe,attachment,sender,reply_to,tracking:Some(tracking)
        })}))
    }).await?;
    let sent = match composed {
        None => return Ok(()),
        Some(Delivery::Telegram { chat, token, text }) => {
            return send_telegram(tenant, id, &chat, &token, &text).await;
        }
        Some(Delivery::Email { recipient, mail }) => deliver(&recipient, *mail).await,
    };
    let sent = match sent {
        Ok(sent) => sent,
        Err(e) => {
            // resta in coda per il prossimo tentativo, con l'errore da leggere nel registro
            let error = e.to_string();
            crate::tenancy::run(tenant, async || {
                Queued::query()
                    .filter(Queued::id.eq(id))
                    .update_values(values! { error: error.as_str() })
                    .await
            })
            .await?;
            return Err(e);
        }
    };
    mark_message(tenant, id, "sent", sent.id(), None)
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))
}

/// Manda su Telegram oggetto e testo, col bot dell'ente o con quello della piattaforma.
async fn send_telegram(
    tenant: Uuid,
    id: Uuid,
    chat: &str,
    token: &str,
    text: &str,
) -> laravel::Result<()> {
    let state = laravel::resolve::<AppState>().await?;
    let sent = crate::actions::telegram::send(&state, token, chat, text).await;
    match sent {
        Ok(reference) => mark_message(tenant, id, "sent", Some(&reference), None)
            .await
            .map_err(|e| laravel::Error::msg(e.to_string())),
        Err(e) => {
            let error = e.to_string();
            crate::tenancy::run(tenant, async || {
                Queued::query()
                    .filter(Queued::id.eq(id))
                    .update_values(values! { error: error.as_str() })
                    .await
            })
            .await?;
            Err(e)
        }
    }
}

/// Stato finale di un messaggio ancora in coda (uno annullato resta com'è). Inviato, i segreti del
/// payload (link con token, allegato) non restano nel database; fallito, restano per «Ritenta».
pub async fn mark_message(
    tenant: Uuid,
    id: Uuid,
    status: &str,
    provider_ref: Option<&str>,
    error: Option<&str>,
) -> Result<(), AppError> {
    crate::tenancy::run(tenant, async || {
        // i segreti escono dal payload nella stessa istruzione (aggregato jsonb)
        Queued::query()
            .filter(Queued::id.eq(id) & Queued::status.eq("queued"))
            .update_values(values! {
                status: status,
                provider_ref: provider_ref,
                error: error,
                sent_at: db::raw!("case when {status} = 'sent' then now() end"),
                payload: db::raw!(
                    "case when {status} = 'sent' then
                         (select coalesce(jsonb_object_agg(key, value), jsonb_build_object()) from jsonb_each(payload)
                          where key not like {SECRET_PREFIX} || '%')
                     else payload end"
                ),
            })
            .await
    })
    .await?;
    Ok(())
}
