//! Il trasporto SMTP che Laravel non ha: le email passano da lettre (Mailpit in sviluppo).
//! Si sceglie con `MAIL_MAILER=smtp` e `SMTP_URL` (es. `smtp://localhost:1025`,
//! `smtps://utente:password@smtp.esempio.it`); il mittente è `MAIL_FROM_ADDRESS`/`MAIL_FROM_NAME`.
//! Un ente con il suo server (`actions::mail_server`) passa dal mailer `TENANT_MAILER`, che lo legge
//! dall'email.

use std::time::Duration;

use laravel::mail::{Email, SentMessage, Transport, TransportOption};
use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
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

/// Il mailer delle email con il server dell'ente (`Server`) fra le opzioni.
pub const TENANT_MAILER: &str = "tenant_smtp";

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Encryption {
    Tls,
    StartTls,
    None,
}

impl Encryption {
    pub fn parse(value: &str) -> Option<Self> {
        [Self::Tls, Self::StartTls, Self::None]
            .into_iter()
            .find(|e| e.as_str() == value)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tls => "tls",
            Self::StartTls => "starttls",
            Self::None => "none",
        }
    }
}

/// Il server di un ente, con la password in chiaro: viaggia con l'email solo in memoria.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub encryption: Encryption,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl TransportOption for Server {
    const NAME: &'static str = "tenant_smtp.server";
}

impl Server {
    async fn transport(&self) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
        // l'host lo scrive l'ente: ci si collega all'IP appena controllato, mai alla rete interna;
        // il certificato resta quello del nome
        let address = crate::actions::webhooks::public_addrs(&self.host, self.port)
            .await?
            .first()
            .map_or_else(|| self.host.clone(), |a| a.ip().to_string());
        let tls = || TlsParameters::new(self.host.clone()).map_err(|e| e.to_string());
        let mut builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(address)
            .port(self.port)
            .timeout(Some(Duration::from_secs(15)))
            .tls(match self.encryption {
                Encryption::Tls => Tls::Wrapper(tls()?),
                Encryption::StartTls => Tls::Required(tls()?),
                Encryption::None => Tls::None,
            });
        if let (Some(user), Some(password)) = (&self.username, &self.password) {
            builder = builder.credentials(Credentials::new(user.clone(), password.clone()));
        }
        Ok(builder.build())
    }

    /// Prova collegamento, cifratura e accesso, senza mandare niente.
    pub async fn check(&self) -> Result<(), String> {
        let transport = self.transport().await?;
        match tokio::time::timeout(Duration::from_secs(30), transport.test_connection()).await {
            Ok(Ok(true)) => Ok(()),
            Ok(Err(e)) => Err(e.to_string()),
            Ok(Ok(false)) | Err(_) => Err("il server non risponde".into()),
        }
    }
}

/// Il trasporto delle email degli enti con un server proprio.
pub struct TenantSmtp;

impl Transport for TenantSmtp {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let server = email
            .option::<Server>()?
            .ok_or_else(|| laravel::Error::msg("email senza il server dell'ente"))?;
        deliver(
            &server.transport().await.map_err(laravel::Error::msg)?,
            email,
        )
        .await
    }
}

/// Un indirizzo che si può scrivere in un'email: uno sbagliato le fermerebbe tutte.
pub fn valid_address(address: &str) -> bool {
    crate::actions::persons::valid_email(address) && address.parse::<lettre::Address>().is_ok()
}

fn mailbox(address: impl std::fmt::Display) -> laravel::Result<Mailbox> {
    address
        .to_string()
        .parse()
        .map_err(|e| laravel::Error::msg(format!("indirizzo non valido: {e}")))
}

/// L'header con la riga del registro «Email inviate».
pub const EMAIL_ID: &str = "X-Civica-Email-Id";

/// Il messaggio MIME dell'email già composta da Laravel, con gli allegati (un PDF inviato).
pub async fn message(email: &Email) -> laravel::Result<Message> {
    let from = mailbox(email.from())?;
    // lo stesso a ogni tentativo, così chi riceve due volte la stessa email la riconosce
    let id = email
        .headers()
        .iter()
        .find(|(name, _)| name == EMAIL_ID)
        .map_or_else(|| uuid::Uuid::new_v4().to_string(), |(_, id)| id.clone());
    let mut builder = Message::builder()
        .message_id(Some(format!("<{id}@{}>", from.email.domain())))
        .from(from)
        .subject(email.subject());
    for address in email.reply_to() {
        builder = builder.reply_to(mailbox(address)?);
    }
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
        deliver(&self.transport, email).await
    }
}

async fn deliver(
    transport: &AsyncSmtpTransport<Tokio1Executor>,
    email: &Email,
) -> laravel::Result<SentMessage> {
    let response = transport
        .send(message(email).await?)
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(response
        .message()
        .next()
        .map(SentMessage::new)
        .unwrap_or_default())
}
