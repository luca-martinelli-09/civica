//! L'applicazione Laravel: rotte, middleware, servizi, migrazioni e lavori periodici.

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::sqlx::SqlSafeStr;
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
                .append(layer(axum::middleware::from_fn(crate::guard::headers)))
                .append(layer(axum::middleware::from_fn(crate::guard::same_origin)))
                .append(layer(axum::middleware::from_fn(crate::guard::limit)));
            // TRUST_PROXY: indirizzi o reti dei proxy davanti all'API (es. `172.18.0.0/16`),
            // separati da virgole; `false` o vuoto, nessuno. Solo da questi Laravel accetta
            // X-Forwarded-For, e `request.ip()` è anche l'IP di limiti e audit (`client_ip`)
            let proxies = std::env::var("TRUST_PROXY").unwrap_or_default();
            // un valore sbagliato ferma l'avvio: senza, ogni client avrebbe l'IP del proxy
            match trusted_proxies(&proxies) {
                Ok(Some(list)) => {
                    if let Err(e) = middleware.try_trust_proxies(list.iter().map(String::as_str)) {
                        panic!("TRUST_PROXY: {e}");
                    }
                }
                Ok(None) => {}
                Err(e) => panic!("TRUST_PROXY: {e}"),
            }
        })
        .with_errors(|errors, _| {
            errors.respond(crate::error::laravel_response);
        })
        // la verifica in due passaggi della console si decide all'avvio, non alla prima richiesta:
        // spenta in produzione senza conferma ferma il server, spenta lo scrive nei log
        .booted(async |_| {
            crate::validate_production(|name|std::env::var(name).ok()).map_err(laravel::Error::msg)?;
            let on = crate::operator_two_factor(|name| std::env::var(name).ok())
                .map_err(laravel::Error::msg)?;
            if !on {
                tracing::warn!(
                    "OPERATOR_2FA=false: verifica in due passaggi della console disattivata, gli operatori entrano con la sola password"
                );
            }
            Ok(())
        })
        .with_services(|app| {
            app.singleton(async |_| {
                AppState::from_env()
                    .await
                    .map_err(|e| laravel::Error::msg(e.to_string()))
            });
            app.mail()
                .extend("smtp", async |_, _| crate::smtp::Smtp::from_env())
                .extend(crate::smtp::TENANT_MAILER, async |_, _| {
                    Ok(crate::smtp::TenantSmtp)
                });
        })
        .with_config(|config, env| {
            // La connessione predefinita è `app_user` (DATABASE_URL), soggetta alla RLS; `owner`
            // possiede le tabelle e fa le migrazioni (`migrate --database owner`).
            // Tetti per sessione di `app_user`: una query o una transazione ferma (un servizio
            // esterno che non risponde) non tiene una connessione del pool senza limite. Qui e non
            // con `alter role`, che `app_owner` non può dare; migrazioni e backup (`owner`) no.
            let default = config.database.default.clone();
            if let Some(connection) = config.database.connections.get_mut(&default) {
                connection.init_sql.extend([
                    "set statement_timeout = '30s'".into_sql_str(),
                    "set idle_in_transaction_session_timeout = '60s'".into_sql_str(),
                ]);
            }
            if let Some(url)=env.get::<String>("OWNER_DATABASE_URL").filter(|url|!url.trim().is_empty()){
                config.database.add_connection("owner",ConnectionConfig::new(url).max_connections(2));
            }
            for name in ["smtp", crate::smtp::TENANT_MAILER] {
                config
                    .mail
                    .add_mailer(name, laravel::config::mail::MailerConfig::custom(name));
            }
        })
}

/// I proxy fidati da `TRUST_PROXY`: `None` se vuoto o `false`. Si rifiutano i valori che fidano
/// di tutti (`*`, `true`, `0.0.0.0/0`, `::/0`): Laravel prenderebbe il primo indirizzo di
/// X-Forwarded-For, che sceglie il client.
fn trusted_proxies(value: &str) -> Result<Option<Vec<String>>, String> {
    if matches!(value.trim(), "" | "false") {
        return Ok(None);
    }
    let list: Vec<String> = value.split(',').map(|p| p.trim().to_owned()).collect();
    if let Some(all) = list
        .iter()
        .find(|p| matches!(p.as_str(), "*" | "true" | "0.0.0.0/0" | "::/0"))
    {
        return Err(format!(
            "`{all}` fida di tutti, servono gli indirizzi dei proxy"
        ));
    }
    Ok(Some(list))
}

#[cfg(test)]
mod tests {
    use super::trusted_proxies;

    #[test]
    fn trust_proxy_valori() {
        assert_eq!(trusted_proxies(""), Ok(None));
        assert_eq!(trusted_proxies(" false "), Ok(None));
        for all in ["*", "true", "0.0.0.0/0", "::/0", "10.0.0.1, ::/0"] {
            assert!(trusted_proxies(all).is_err(), "{all}");
        }
        assert_eq!(
            trusted_proxies("127.0.0.1"),
            Ok(Some(vec!["127.0.0.1".to_owned()]))
        );
        assert_eq!(
            trusted_proxies("10.0.0.0/8, 192.168.1.1"),
            Ok(Some(vec![
                "10.0.0.0/8".to_owned(),
                "192.168.1.1".to_owned()
            ]))
        );
    }
}
