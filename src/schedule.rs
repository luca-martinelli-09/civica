//! I lavori periodici (`schedule:run` ogni minuto, `schedule:work` in sviluppo). Ognuno gira ente
//! per ente, ciascuno nella sua transazione: un errore su un ente non ferma gli altri.

use laravel::container::Inject;
use laravel::schedule::{self, Schedule};

use crate::AppState;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // i lucchetti contro le sovrapposizioni stanno nella cache condivisa (tabella `cache_locks`)
    schedule.use_cache("database");
    schedule_backup(schedule);
    if std::env::var("BACKUP_ONLY").as_deref() == Ok("true") {
        return;
    }
    schedule
        .call(webhooks)
        .name("webhook-in-scadenza")
        .every_five_seconds()
        .without_overlapping();
    schedule
        .call(holds)
        .name("prenotazioni-trattenute")
        .every_minute()
        .without_overlapping();
    schedule
        .call(payments)
        .name("incassi-online")
        .every_two_minutes()
        .without_overlapping();
    schedule
        .call(offers)
        .name("posti-offerti")
        .every_five_minutes()
        .without_overlapping();
    schedule
        .call(maintenance)
        .name("revisioni-dei-beni")
        .hourly()
        .without_overlapping();
    schedule
        .call(documents)
        .name("avvisi-dei-documenti")
        .hourly()
        .without_overlapping();
    schedule
        .call(members)
        .name("stato-dei-soci")
        .hourly()
        .without_overlapping();
    schedule
        .call(suspensions)
        .name("iscrizioni-sospese")
        .hourly()
        .without_overlapping();
    schedule
        .call(completions)
        .name("iscrizioni-concluse")
        .hourly()
        .without_overlapping();
    schedule
        .call(dunning)
        .name("solleciti-delle-rate")
        .hourly()
        .without_overlapping();
    schedule
        .call(credit)
        .name("credito-scaduto")
        .hourly()
        .without_overlapping();
    schedule
        .call(trash)
        .name("cestino")
        .hourly()
        .without_overlapping();
    schedule
        .call(orphans)
        .name("media-orfani")
        .daily_at("02:30")
        .without_overlapping();
    schedule
        .call(recoveries)
        .name("recuperi-scaduti")
        .hourly()
        .without_overlapping();
    schedule
        .call(sessions)
        .name("sessioni-di-pagamento")
        .hourly()
        .without_overlapping();
    schedule
        .call(limits)
        .name("limiti-di-frequenza")
        .hourly()
        .without_overlapping();
    schedule
        .call(exports)
        .name("esportazioni-programmate")
        .hourly()
        .without_overlapping();
    schedule
        .call(digests)
        .name("riepilogo-delle-iscrizioni")
        .hourly()
        .without_overlapping();
}

fn schedule_backup(schedule: &mut Schedule) {
    // il backup notturno di ogni ente (01:00 UTC) nella cartella `BACKUP_DIR`, da copiare fuori
    // sede; giorni da tenere `BACKUP_KEEP_DAYS` (se manca, quelli del comando). Senza cartella il
    // compito non c'è
    if let Ok(dir) = std::env::var("BACKUP_DIR")
        && !dir.trim().is_empty()
    {
        let mut args = vec![dir];
        // vuoto vale non impostato; un valore non numerico ferma l'avvio, non il backup notturno
        let keep = std::env::var("BACKUP_KEEP_DAYS").unwrap_or_default();
        if !keep.trim().is_empty() {
            if keep.trim().parse::<u32>().is_err() {
                panic!("BACKUP_KEEP_DAYS: `{keep}` non è un numero di giorni");
            }
            args.push(keep.trim().to_owned());
        }
        schedule
            .command("backup-all")
            .args(args)
            .daily_at("01:00")
            .without_overlapping();
    }
}

fn done<T, E: std::fmt::Display>(result: Result<T, E>) -> laravel::Result<()> {
    result
        .map(|_| ())
        .map_err(|e| laravel::Error::msg(e.to_string()))
}

async fn webhooks() -> laravel::Result<()> {
    crate::actions::webhooks::dispatch_due().await.map(|_| ())
}

async fn holds() -> laravel::Result<()> {
    done(crate::actions::bookings::expire_holds().await)
}

async fn offers() -> laravel::Result<()> {
    done(crate::actions::waitlist::expire_offers().await)
}

/// Gli incassi online il cui esito non è arrivato col webhook, chiesti ai provider.
async fn payments(state: Inject<AppState>) -> laravel::Result<()> {
    let providers = crate::delivery::providers(&state);
    done(
        crate::actions::providers::poll_pending(
            &providers,
            &state.base_domain,
            state.secure_cookies,
        )
        .await,
    )
}

async fn maintenance() -> laravel::Result<()> {
    done(crate::actions::inventory::send_maintenance_reminders().await)
}

async fn documents() -> laravel::Result<()> {
    done(crate::actions::documents::send_reminders().await)
}

async fn members() -> laravel::Result<()> {
    done(crate::membership::recompute_all().await)
}

async fn suspensions() -> laravel::Result<()> {
    done(crate::actions::suspensions::resume_due().await)
}

async fn completions() -> laravel::Result<()> {
    done(crate::actions::completions::complete_all().await)
}

async fn dunning() -> laravel::Result<()> {
    done(crate::actions::dunning::send_notices().await)
}

async fn credit() -> laravel::Result<()> {
    done(crate::actions::credit::expire().await)
}

async fn trash() -> laravel::Result<()> {
    done(crate::actions::trash::purge().await)?;
    done(crate::actions::oauth::forget_unused_clients().await)?;
    // con il cestino: anche questi dati si tengono 30 giorni
    done(crate::actions::family_signups::expire().await)
}

async fn orphans() -> laravel::Result<()> {
    done(crate::actions::media::sweep_all().await)
}

async fn recoveries() -> laravel::Result<()> {
    done(crate::actions::recoveries::expire().await)
}

async fn sessions() -> laravel::Result<()> {
    done(crate::actions::providers::expire_sessions().await)
}

async fn limits() -> laravel::Result<()> {
    done(crate::guard::sweep().await)
}

async fn exports() -> laravel::Result<()> {
    done(crate::actions::document_bundles::expire().await)?;
    done(crate::actions::exports::send_scheduled().await)
}

/// Il riepilogo serale delle iscrizioni ai responsabili.
async fn digests(state: Inject<AppState>) -> laravel::Result<()> {
    done(
        crate::actions::notifications::send_digests(
            crate::support::time::now_utc(),
            None,
            &state.base_domain,
            state.secure_cookies,
        )
        .await,
    )
}
