//! L'invio dei messaggi accodati (job `SendMessage`): si compongono col modello dell'ente e
//! partono come `TenantEmail`, un mailable di Laravel.

use base64::Engine as _;
use laravel::mail::{Attachment, Mailable, Message};
use uuid::Uuid;

use laravel::db::{self, values};

use crate::AppState;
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
        if let Some(url) = &self.unsubscribe {
            message = message
                .header("List-Unsubscribe", format!("<{url}>"))
                .header("List-Unsubscribe-Post", "List-Unsubscribe=One-Click");
        }
        Ok(message)
    }
}

/// I provider per il controllo degli incassi online: Stripe, se configurato, e PayPal, che ha le
/// chiavi di ogni entità.
pub fn providers(
    state: &AppState,
) -> Vec<std::sync::Arc<dyn crate::actions::providers::PaymentProvider>> {
    let mut all: Vec<std::sync::Arc<dyn crate::actions::providers::PaymentProvider>> =
        vec![std::sync::Arc::new(crate::actions::paypal::PaypalProvider(
            state.clone(),
        ))];
    if let Some(s) = state.stripe.clone() {
        all.push(std::sync::Arc::new(crate::actions::stripe::StripeProvider(
            s,
        )));
    }
    all
}

/// Invia un messaggio in coda, se è ancora da inviare (un tentativo precedente può averlo fatto, o
/// l'hanno annullato). Ogni tentativo si conta, con l'oggetto composto e l'errore se non parte.
pub async fn send_message(tenant: Uuid, id: Uuid) -> laravel::Result<()> {
    let composed = crate::tenancy::run(tenant, async || -> laravel::Result<_> {
        let Queued {
            channel,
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
        Ok(Some((channel, recipient, subject, text, html, payload)))
    })
    .await?;
    let Some((channel, recipient, subject, text, html, payload)) = composed else {
        return Ok(());
    };
    if channel != "email" {
        return Err(laravel::Error::msg(format!(
            "canale non ancora supportato: {channel}"
        )));
    }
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
    let sent = laravel::mail::to(recipient.as_str())
        .send(TenantEmail {
            subject,
            text,
            html,
            unsubscribe,
            attachment,
        })
        .await;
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
