//! Worker dei job (`platform.job`): li prende con `FOR UPDATE SKIP LOCKED`, così più istanze
//! non eseguono lo stesso job; ogni job gira nella transazione del suo ente.

use crate::sql::Fetch as _;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::mail::{Email, Mailer};
use crate::messages::{SECRET_PREFIX, render};
use laravel::container::Inject;

const LOCK: &str = "5 minutes";

#[derive(sqlx::FromRow)]
struct Job {
    id: i64,
    tenant_id: Option<Uuid>,
    kind: String,
    payload: Value,
    attempts: i32,
    max_attempts: i32,
}

/// Il controllo degli incassi online presso i provider: quali provider (Stripe, se configurato).
fn providers(state: &AppState) -> Vec<std::sync::Arc<dyn crate::providers::PaymentProvider>> {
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

/// Tick `lavori` (ogni 2 secondi): esegue i job pronti finché ce ne sono.
pub async fn run_jobs(state: Inject<AppState>) {
    loop {
        match run_next(&state.pool, &Mailer::Laravel).await {
            Ok(true) => continue,
            Ok(false) => break,
            Err(e) => {
                tracing::error!(error = %e, "worker");
                break;
            }
        }
    }
}

/// Tick `incassi-online` (ogni 2 minuti): gli incassi online il cui esito non è arrivato col
/// webhook, chiesti ai provider. I biglietti e le prenotazioni trattenute durano minuti.
pub async fn poll_payments(state: Inject<AppState>) {
    let providers = providers(&state);
    if providers.is_empty() {
        return;
    }
    if let Err(e) = crate::providers::poll_pending(
        &state.pool,
        &providers,
        &state.base_domain,
        state.secure_cookies,
    )
    .await
    {
        tracing::error!(error = %e, "stato dei pagamenti online");
    }
}

/// Tick `prenotazioni-trattenute` (ogni minuto): le prenotazioni trattenute durano minuti.
pub async fn expire_holds(state: Inject<AppState>) {
    if let Err(e) = crate::bookings::expire_holds(&state.pool).await {
        tracing::error!(error = %e, "prenotazioni trattenute scadute");
    }
}

/// Tick `posti-offerti` (ogni 5 minuti): le offerte dei posti liberati scadono all'ora.
pub async fn expire_offers(state: Inject<AppState>) {
    if let Err(e) = crate::waitlist::expire_offers(&state.pool).await {
        tracing::error!(error = %e, "posti offerti dalla lista d'attesa");
    }
}

/// Tick `scadenze-e-avvisi` (ogni ora): scadenze, avvisi e invii programmati; ogni avviso
/// parte una volta sola.
pub async fn hourly(state: Inject<AppState>) {
    let pool = &state.pool;
    if let Err(e) = crate::inventory::send_maintenance_reminders(pool).await {
        tracing::error!(error = %e, "promemoria delle revisioni dei beni");
    }
    if let Err(e) = crate::documents::send_reminders(pool).await {
        tracing::error!(error = %e, "avvisi dei documenti");
    }
    if let Err(e) = crate::membership::recompute_all(pool).await {
        tracing::error!(error = %e, "stato dei soci");
    }
    if let Err(e) = crate::suspensions::resume_due(pool).await {
        tracing::error!(error = %e, "ripresa delle iscrizioni sospese");
    }
    if let Err(e) = crate::dunning::send_notices(pool).await {
        tracing::error!(error = %e, "promemoria e solleciti delle rate");
    }
    if let Err(e) = crate::credit::expire(pool).await {
        tracing::error!(error = %e, "credito scaduto");
    }
    if let Err(e) = crate::trash::purge(pool).await {
        tracing::error!(error = %e, "cestino");
    }
    if let Err(e) = crate::recoveries::expire(pool).await {
        tracing::error!(error = %e, "recuperi scaduti");
    }
    if let Err(e) = crate::providers::expire_sessions(pool).await {
        tracing::error!(error = %e, "sessioni di pagamento scadute");
    }
    if let Err(e) = crate::guard::sweep(pool).await {
        tracing::error!(error = %e, "contatori dei limiti di frequenza");
    }
    if let Err(e) = crate::exports::send_scheduled(pool).await {
        tracing::error!(error = %e, "esportazioni programmate");
    }
    if let Err(e) = crate::notifications::send_digests(
        pool,
        chrono::Utc::now(),
        None,
        &state.base_domain,
        state.secure_cookies,
    )
    .await
    {
        tracing::error!(error = %e, "riepilogo serale delle iscrizioni");
    }
}

/// Esegue un job pronto, se c'è. `true` se ne ha eseguito uno.
pub async fn run_next(pool: &PgPool, mailer: &Mailer) -> Result<bool, AppError> {
    run_next_for(pool, mailer, None).await
}

/// Come `run_next`, solo per i job di un ente: i test non toccano quelli degli altri.
pub async fn run_next_for(
    pool: &PgPool,
    mailer: &Mailer,
    tenant: Option<Uuid>,
) -> Result<bool, AppError> {
    let job: Option<Job> = crate::sql::query_built(&format!(
        "update platform.job set locked_until = now() + interval '{LOCK}', attempts = attempts + 1
         where id = (select id from platform.job
                     where done_at is null and run_at <= now()
                       and (locked_until is null or locked_until < now())
                       and attempts < max_attempts and ($1::uuid is null or tenant_id = $1)
                     order by run_at limit 1 for update skip locked)
         returning id, tenant_id, kind, payload, attempts, max_attempts"
    ))
    .bind(tenant)
    .optional()
    .await?;
    let Some(job) = job else { return Ok(false) };

    let result = match job.kind.as_str() {
        "send_message" => send_message(pool, mailer, &job).await,
        "webhook" => match job.tenant_id {
            Some(tenant) => {
                crate::webhooks::run_job(tenant, &job.payload, job.attempts, job.max_attempts).await
            }
            None => Err("webhook senza ente".into()),
        },
        "export" => match job.tenant_id {
            Some(tenant) => crate::exports::run_job(tenant, &job.payload).await,
            None => Err("esportazione senza ente".into()),
        },
        other => Err(format!("tipo di job sconosciuto: {other}")),
    };
    match result {
        Ok(()) => {
            crate::sql::query("update platform.job set done_at = now(), locked_until = null, last_error = null where id = $1")
                .bind(job.id).exec()
                .await?;
        }
        Err(error) => {
            tracing::warn!(job = job.id, kind = job.kind, error, "job non riuscito");
            // nuovo tentativo con attesa crescente: 1, 4, 9… minuti
            crate::sql::query(
                "update platform.job set locked_until = null, last_error = $2,
                        run_at = now() + make_interval(mins => $3) where id = $1",
            )
            .bind(job.id)
            .bind(&error)
            .bind(job.attempts * job.attempts)
            .exec()
            .await?;
            if job.attempts >= job.max_attempts && job.kind == "send_message" {
                mark_message(pool, &job, "failed", None, Some(&error)).await?;
            }
        }
    }
    Ok(true)
}

fn message_id(job: &Job) -> Result<Uuid, String> {
    job.payload["message_id"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "job senza message_id".to_owned())
}

async fn send_message(pool: &PgPool, mailer: &Mailer, job: &Job) -> Result<(), String> {
    let tenant = job.tenant_id.ok_or("messaggio senza ente")?;
    let id = message_id(job)?;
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
    .bind(id).one()
    .await?;
        if status != "queued" {
            return Ok(None); // già inviato da un tentativo precedente
        }
        // in HTML col template e il modello dell'ente; se qualcosa non si compone parte il testo di sistema
        let (subject, body, html) =
            match crate::emails::compose(&template, &locale, &payload, None).await {
                Ok(c) => (c.subject, c.text, Some(c.html)),
                Err(e) => {
                    tracing::warn!(error = %e, template, "email senza HTML");
                    let (subject, body) = render(&template, &locale, &payload);
                    (subject, body, None)
                }
            };
        Ok(Some((channel, recipient, subject, body, html, payload)))
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some((channel, recipient, subject, body, html, payload)) = composed else {
        return Ok(());
    };
    // la pagina della disiscrizione nel corpo, l'API in un clic nell'intestazione
    let unsubscribe = payload["secret_unsubscribe"]
        .as_str()
        .map(|page| page.replace("/disiscrizione/", "/api/public/unsubscribe/"));
    if channel != "email" {
        return Err(format!("canale non ancora supportato: {channel}"));
    }
    let provider_ref = mailer
        .send(Email {
            to: &recipient,
            subject: &subject,
            body: &body,
            html: html.as_deref(),
            unsubscribe: unsubscribe.as_deref(),
        })
        .await?;
    mark_message(pool, job, "sent", provider_ref.as_deref(), None)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Stato finale del messaggio; i segreti del payload (link con token) non restano nel database.
async fn mark_message(
    _pool: &PgPool,
    job: &Job,
    status: &str,
    provider_ref: Option<&str>,
    error: Option<&str>,
) -> Result<(), AppError> {
    let (Some(tenant), Ok(id)) = (job.tenant_id, message_id(job)) else {
        return Ok(());
    };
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
    .bind(SECRET_PREFIX).exec()
    .await?;
    Ok(())
    })
    .await
}
