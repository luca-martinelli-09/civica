//! I lavori in coda (code di Laravel, driver `database`): ognuno porta con sé il suo ente e gira
//! nella transazione di quell'ente (`in_tenant`), come le richieste.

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
