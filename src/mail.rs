//! Invio delle email del worker: passano da Laravel (`laravel::mail`, il mailer di
//! `MAIL_MAILER`: `smtp` verso Mailpit in sviluppo, `log` dove non c'è posta). `Log` le scrive
//! solo nel log, senza contesto dell'applicazione (alcuni test).

use laravel::mail::Message;

#[derive(Clone)]
pub enum Mailer {
    Laravel,
    Log,
}

pub struct Email<'a> {
    pub to: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
    /// La stessa email in HTML: parte insieme al testo semplice.
    pub html: Option<&'a str>,
    /// Indirizzo della disiscrizione in un clic (RFC 8058), solo per le email facoltative.
    pub unsubscribe: Option<&'a str>,
}

impl Mailer {
    pub async fn send(&self, email: Email<'_>) -> Result<Option<String>, String> {
        match self {
            Self::Log => {
                tracing::info!(
                    to = email.to,
                    subject = email.subject,
                    "email non inviata (nessun SMTP)"
                );
                Ok(None)
            }
            Self::Laravel => {
                let mut message = Message::new().subject(email.subject).text(email.body);
                if let Some(html) = email.html {
                    message = message.html(html);
                }
                if let Some(url) = email.unsubscribe {
                    message = message
                        .header("List-Unsubscribe", format!("<{url}>"))
                        .header("List-Unsubscribe-Post", "List-Unsubscribe=One-Click");
                }
                let sent = laravel::mail::to(email.to)
                    .send(message)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(sent.id().map(str::to_owned))
            }
        }
    }
}
