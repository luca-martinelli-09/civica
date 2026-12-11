//! Il trasporto SMTP che Laravel non ha: le email passano da lettre (Mailpit in sviluppo).
//! Si sceglie con `MAIL_MAILER=smtp` e `SMTP_URL` (es. `smtp://localhost:1025`,
//! `smtps://utente:password@smtp.esempio.it`); il mittente è `MAIL_FROM_ADDRESS`/`MAIL_FROM_NAME`.

use laravel::mail::{Email, SentMessage, Transport};
use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

pub struct Smtp {
    transport: AsyncSmtpTransport<Tokio1Executor>,
}

impl Smtp {
    pub fn from_env() -> laravel::Result<Self> {
        let url = std::env::var("SMTP_URL")
            .map_err(|_| laravel::Error::msg("SMTP_URL mancante per MAIL_MAILER=smtp"))?;
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(&url)
            .map_err(|e| laravel::Error::msg(format!("SMTP_URL non valida: {e}")))?
            .build();
        Ok(Self { transport })
    }
}

fn mailbox(address: impl std::fmt::Display) -> laravel::Result<Mailbox> {
    address
        .to_string()
        .parse()
        .map_err(|e| laravel::Error::msg(format!("indirizzo non valido: {e}")))
}

/// Il messaggio MIME dell'email già composta da Laravel, con gli allegati (un PDF inviato).
pub async fn message(email: &Email) -> laravel::Result<Message> {
    let mut builder = Message::builder()
        .from(mailbox(email.from())?)
        .subject(email.subject());
    for to in email.to() {
        builder = builder.to(mailbox(to)?);
    }
    for (name, value) in email.headers() {
        let name = HeaderName::new_from_ascii(name.clone())
            .map_err(|e| laravel::Error::msg(format!("intestazione non valida: {e}")))?;
        builder = builder.raw_header(HeaderValue::new(name, value.clone()));
    }
    let text = email.text().unwrap_or_default().to_owned();
    let body = match email.html() {
        Some(html) => MultiPart::alternative_plain_html(text, html.to_owned()),
        // senza charset i client leggono gli accenti come Latin-1
        None => MultiPart::alternative().singlepart(SinglePart::plain(text)),
    };
    let fail = |e: &dyn std::fmt::Display| laravel::Error::msg(e.to_string());
    if email.attachments().is_empty() {
        return match email.html() {
            Some(_) => builder.multipart(body),
            None => builder
                .header(ContentType::TEXT_PLAIN)
                .body(email.text().unwrap_or_default().to_owned()),
        }
        .map_err(|e| fail(&e));
    }
    let mut mixed = MultiPart::mixed().multipart(body);
    for file in email.attachments() {
        let kind = ContentType::parse(file.mime_type()).map_err(|e| fail(&e))?;
        mixed = mixed.singlepart(
            Attachment::new(file.file_name().to_owned()).body(file.bytes().await?.to_vec(), kind),
        );
    }
    builder.multipart(mixed).map_err(|e| fail(&e))
}

impl Transport for Smtp {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let response = self
            .transport
            .send(message(email).await?)
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        Ok(response
            .message()
            .next()
            .map(SentMessage::new)
            .unwrap_or_default())
    }
}
