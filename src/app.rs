//! L'applicazione Laravel: rotte, middleware, servizi, migrazioni e lavori periodici.

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::foundation::ApplicationBuilder;
use laravel::http::layer;
use laravel::http::middleware::{
    ConvertEmptyStringsToNull, HandleCors, SecurityHeaders, SpoofMethods, Timeout, TrimStrings,
    TrustHosts,
};

use crate::AppState;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_auth(|auth, _| {
            // gli account dell'ente nella sessione di Laravel (cookie `sid`, tabella `sessions`)
            auth.session::<laravel::model::Users<crate::models::Account>>();
        })
        .with_routing(|routing, _| {
            routing.api(crate::routes::api::routes).health("/health");
        })
        .with_middleware(|middleware, _| {
            // L'API ha già le sue intestazioni di sicurezza (guard.rs), che lasciano incorniciare i
            // widget dai siti dell'ente; i domini propri degli enti non si conoscono in anticipo;
            // il corpo JSON arriva agli handler così com'è, senza spazi tolti né "" diventati null;
            // le pagine chiamano l'API dallo stesso dominio, quindi niente CORS (come prima);
            // niente `_method`: un POST da un'altra pagina non deve poter diventare un DELETE.
            middleware
                .remove::<SecurityHeaders>()
                .remove::<SpoofMethods>()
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
}
