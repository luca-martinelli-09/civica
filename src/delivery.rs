//! L'invio dei messaggi accodati (job `SendMessage`): si compongono col modello dell'ente e
//! partono come `TenantEmail`, un mailable di Laravel.

use laravel::mail::{Mailable, Message};
use serde_json::Value;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::messages::{SECRET_PREFIX, render};
use crate::sql::Fetch as _;

/// Un'email composta dai modelli dell'ente (MiniJinja nel database), con la disiscrizione in un
/// clic (RFC 8058) per le email facoltative.
pub struct TenantEmail {
    pub subject: String,
    pub text: String,
    pub html: Option<String>,
    pub unsubscribe: Option<String>,
}

impl Mailable for TenantEmail {
    fn build(&self) -> laravel::Result<Message> {
        let mut message = Message::new()
            .subject(self.subject.as_str())
            .text(self.text.as_str());
        if let Some(html) = &self.html {
            message = message.html(html.as_str());
        }
        if let Some(url) = &self.unsubscribe {
            message = message
                .header("List-Unsubscribe", format!("<{url}>"))
                .header("List-Unsubscribe-Post", "List-Unsubscribe=One-Click");
        }
        Ok(message)
    }
}

/// I provider per il controllo degli incassi online (Stripe, se configurato).
pub fn providers(state: &AppState) -> Vec<std::sync::Arc<dyn crate::providers::PaymentProvider>> {
    state
        .stripe
        .clone()
        .map(|s| {
            std::sync::Arc::new(crate::stripe::StripeProvider(s))
                as std::sync::Arc<dyn crate::providers::PaymentProvider>
        })
        .into_iter()
        .collect()
}

/// Invia un messaggio in coda, se è ancora da inviare (un tentativo precedente può averlo fatto).
pub async fn send_message(tenant: Uuid, id: Uuid) -> laravel::Result<()> {
    let composed = crate::tenancy::run(tenant, async || -> laravel::Result<_> {
        let (channel, recipient, template, locale, payload, status): (
            String,
            String,
            String,
            String,
            Value,
            String,
        ) = crate::sql::query(
            "select channel, recipient, template, locale, payload, status from message where id = $1",
        )
        .bind(id)
        .one()
        .await?;
        if status != "queued" {
            return Ok(None);
        }
        // in HTML col template e il modello dell'ente; se qualcosa non si compone parte il testo di sistema
        let (subject, text, html) =
            match crate::emails::compose(&template, &locale, &payload, None).await {
                Ok(c) => (c.subject, c.text, Some(c.html)),
                Err(e) => {
                    tracing::warn!(error = %e, template, "email senza HTML");
                    let (subject, body) = render(&template, &locale, &payload);
                    (subject, body, None)
                }
            };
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
    let sent = laravel::mail::to(recipient.as_str())
        .send(TenantEmail {
            subject,
            text,
            html,
            unsubscribe,
        })
        .await?;
    mark_message(tenant, id, "sent", sent.id(), None)
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))
}

/// Stato finale del messaggio; i segreti del payload (link con token) non restano nel database.
pub async fn mark_message(
    tenant: Uuid,
    id: Uuid,
    status: &str,
    provider_ref: Option<&str>,
    error: Option<&str>,
) -> Result<(), AppError> {
    crate::tenancy::run(tenant, async || {
        crate::sql::query(
            "update message set status = $2, provider_ref = $3, error = $4,
                    sent_at = case when $2 = 'sent' then now() end,
                    payload = (select coalesce(jsonb_object_agg(key, value), '{}') from jsonb_each(payload)
                               where key not like $5 || '%')
             where id = $1",
        )
        .bind(id)
        .bind(status)
        .bind(provider_ref)
        .bind(error)
        .bind(SECRET_PREFIX)
        .exec()
        .await
    })
    .await?;
    Ok(())
}
