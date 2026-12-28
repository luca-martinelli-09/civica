//! I lavori in coda (code di Laravel, driver `database`): ognuno porta con sé il suo ente e gira
//! nella transazione di quell'ente (`in_tenant`), come le richieste.

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use laravel::queue::{IntoMiddleware, Next, Queueable, job, middleware};
use uuid::Uuid;

/// Il lavoro gira nella transazione del suo ente: la RLS vede solo le sue righe.
#[middleware]
pub async fn in_tenant(next: Next, tenant: Uuid) -> laravel::Result<()> {
    crate::tenancy::run(tenant, async || next.run().await).await
}

/// Un'email accodata (`message`): si compone col modello dell'ente e parte.
#[derive(Queueable)]
pub struct SendMessage {
    pub tenant: Uuid,
    pub message_id: Uuid,
}

#[job(name = "messages.send", tries = 5, backoff = [1.minutes(), 4.minutes(), 9.minutes(), 16.minutes()])]
impl SendMessage {
    async fn handle(self) -> laravel::Result<()> {
        crate::delivery::send_message(self.tenant, self.message_id).await
    }

    async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        let error = error.to_string();
        crate::delivery::mark_message(self.tenant, self.message_id, "failed", None, Some(&error))
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))
    }
}

/// Una consegna di webhook arrivata al suo orario (`actions::webhooks::dispatch_due`).
#[derive(Queueable)]
pub struct DeliverWebhook {
    pub tenant: Uuid,
    pub delivery_id: Uuid,
    pub scheduled_at: chrono::DateTime<chrono::Utc>,
}

#[job(name = "webhooks.deliver", tries = 5, backoff = [1.minutes(), 4.minutes(), 9.minutes(), 16.minutes()])]
impl DeliverWebhook {
    async fn handle(self, attempt: &laravel::queue::Attempt) -> laravel::Result<()> {
        let attempt = i32::try_from(attempt.number()).unwrap_or(i32::MAX);
        crate::actions::webhooks::deliver(
            self.tenant,
            self.delivery_id,
            self.scheduled_at,
            attempt,
            5,
        )
        .await
        .map_err(laravel::Error::msg)
    }
}

/// Il file di un'esportazione richiesta o programmata.
#[derive(Queueable)]
pub struct BuildExport {
    pub tenant: Uuid,
    pub run_id: Uuid,
}

#[job(name = "exports.build", tries = 3, backoff = 1.minutes())]
impl BuildExport {
    fn middleware(&self) -> impl IntoMiddleware {
        in_tenant(self.tenant)
    }

    async fn handle(self) -> laravel::Result<()> {
        crate::actions::exports::build_run(self.run_id).await
    }
}

/// Un'email della piattaforma, fuori da ogni ente (l'invito di un operatore della console): il
/// testo di sistema in Fluent, senza il registro delle email di un ente.
#[derive(Queueable)]
pub struct SendPlatformEmail {
    pub recipient: String,
    pub template: String,
    pub locale: String,
    pub payload: serde_json::Value,
}

impl SendPlatformEmail {
    const CONTEXT: &str = "platform_email";

    /// L'email coi dati cifrati: il link segreto non resta leggibile nella coda.
    pub fn sealed(
        master: &crate::crypto::MasterKey,
        recipient: String,
        template: &str,
        locale: &str,
        payload: &serde_json::Value,
    ) -> Self {
        let id = Uuid::new_v4();
        let bytes = payload.to_string();
        let sealed = crate::crypto::encrypt_platform(master, Self::CONTEXT, id, bytes.as_bytes());
        Self {
            recipient,
            template: template.into(),
            locale: locale.into(),
            payload: serde_json::json!({ "id": id, "sealed": BASE64.encode(sealed) }),
        }
    }

    async fn open(&self) -> laravel::Result<serde_json::Value> {
        // un'email accodata prima della cifratura
        let Some(sealed) = self.payload["sealed"].as_str() else {
            return Ok(self.payload.clone());
        };
        let id: Uuid = serde_json::from_value(self.payload["id"].clone())?;
        let bytes = BASE64
            .decode(sealed)
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        let master = laravel::resolve::<crate::AppState>()
            .await?
            .master_key
            .clone();
        let plain = crate::crypto::decrypt_platform(&master, Self::CONTEXT, id, &bytes)?;
        Ok(serde_json::from_slice(&plain)?)
    }
}

#[job(name = "platform.email", tries = 5, backoff = [1.minutes(), 4.minutes(), 9.minutes(), 16.minutes()])]
impl SendPlatformEmail {
    async fn handle(self) -> laravel::Result<()> {
        let payload = self.open().await?;
        let (subject, text) = crate::messages::render(&self.template, &self.locale, &payload);
        laravel::mail::to(self.recipient.as_str())
            .send(crate::delivery::TenantEmail {
                subject,
                text,
                html: None,
                unsubscribe: None,
                attachment: None,
                sender: None,
                reply_to: None,
                tracking: None,
            })
            .await?;
        Ok(())
    }
}

/// Il PDF unico dei documenti di più record (`document_bundle`). Fuori da una transazione sola: la
/// conversione dura anche minuti e l'avanzamento si deve vedere.
#[derive(Queueable)]
pub struct BuildDocumentBundle {
    pub tenant: Uuid,
    pub bundle_id: Uuid,
    /// L'indirizzo dell'ente, per il QR delle tessere.
    pub origin: String,
}

#[job(name = "documents.bundle", timeout = 15.minutes())]
impl BuildDocumentBundle {
    async fn handle(self) -> laravel::Result<()> {
        crate::actions::document_bundles::build(self.tenant, self.bundle_id, &self.origin).await
    }

    async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        tracing::error!(bundle = %self.bundle_id, %error, "PDF unico non riuscito");
        crate::actions::document_bundles::mark_failed(self.tenant, self.bundle_id).await
    }
}
