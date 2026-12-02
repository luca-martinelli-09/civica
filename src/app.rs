//! L'applicazione Laravel: rotte, middleware, servizi, migrazioni e lavori periodici.

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::foundation::ApplicationBuilder;
use laravel::http::layer;
use laravel::http::middleware::{
    ConvertEmptyStringsToNull, HandleCors, SecurityHeaders, Timeout, TrimStrings, TrustHosts,
};
use laravel::time::ToSpan;

use crate::AppState;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_routing(|routing, _| {
            routing.api(crate::routes::api).health("/health");
        })
        .with_middleware(|middleware, _| {
            // L'API ha già le sue intestazioni di sicurezza (guard.rs), che lasciano incorniciare i
            // widget dai siti dell'ente; i domini propri degli enti non si conoscono in anticipo;
            // il corpo JSON arriva agli handler così com'è, senza spazi tolti né "" diventati null;
            // le pagine chiamano l'API dallo stesso dominio, quindi niente CORS (come prima).
            middleware
                .remove::<SecurityHeaders>()
                .remove::<HandleCors>()
                .remove::<TrustHosts>()
                .remove::<TrimStrings>()
                .remove::<ConvertEmptyStringsToNull>()
                // esportazioni e backup possono durare più dei 30 secondi predefiniti
                .append(Timeout::none())
                // X-Forwarded-For arriva intatto: quale indirizzo vale lo decide `client_ip`
                // (tenancy.rs) con TRUST_PROXY, come prima; Laravel non lo usa per nulla
                .trust_proxies(["*"])
                .append(layer(axum::middleware::from_fn(crate::guard::headers)))
                .append(layer(axum::middleware::from_fn(crate::guard::limit)));
        })
        .with_errors(|errors, _| {
            errors.respond(crate::error::laravel_response);
        })
        .with_services(|app| {
            app.singleton(async |_| {
                AppState::from_env()
                    .await
                    .map_err(|e| laravel::Error::msg(e.to_string()))
            });
            app.mail()
                .extend("smtp", async |_, _| crate::smtp::Smtp::from_env());
        })
        .with_config(|config, env| {
            // La connessione predefinita è `app_user` (DATABASE_URL), soggetta alla RLS; `owner`
            // possiede le tabelle e fa le migrazioni (`migrate --database owner`).
            config.database.add_connection(
                "owner",
                ConnectionConfig::new(env.get::<String>("OWNER_DATABASE_URL").unwrap_or_default())
                    .max_connections(2),
            );
            config
                .mail
                .add_mailer("smtp", laravel::config::mail::MailerConfig::custom("smtp"));
        })
        .with_ticks(|ticks, _| {
            // Il worker gira nel processo che serve l'API; con più istanze si spartiscono i job
            // (SKIP LOCKED). I compiti periodici hanno ognuno la sua cadenza.
            ticks
                .every(2.seconds(), crate::worker::run_jobs)
                .name("lavori")
                .when(|h| h.is_server());
            ticks
                .every(60.seconds(), crate::worker::expire_holds)
                .name("prenotazioni-trattenute")
                .immediately()
                .when(|h| h.is_server());
            ticks
                .every(5.minutes(), crate::worker::expire_offers)
                .name("posti-offerti")
                .immediately()
                .when(|h| h.is_server());
            ticks
                .every(1.hour(), crate::worker::hourly)
                .name("scadenze-e-avvisi")
                .immediately()
                .when(|h| h.is_server());
            ticks
                .every(2.minutes(), crate::worker::poll_payments)
                .name("incassi-online")
                .when(|h| h.is_server());
        })
}
