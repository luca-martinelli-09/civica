#![recursion_limit = "256"]
pub mod actions;
mod app;
pub mod auth;
pub mod backup;
pub mod bank_files;
pub mod booking_flow;
pub mod booking_shares;
mod commands;
pub mod config_io;
pub mod crypto;
pub mod delivery;
pub mod dns;
pub mod enrollment_summary;
pub mod error;
pub mod events;
pub mod examples;
pub mod files;
pub mod forms;
pub mod guard;
pub mod http;
pub mod i18n;
pub mod jobs;
pub mod layouts;
pub mod levels;
pub mod mcp;
pub mod membership;
pub mod membership_fees;
pub mod messages;
pub mod models;
pub mod pagination;
pub mod pdf;
pub mod permissions;
pub mod rich_text;
pub mod routes;
mod sandbox;
mod schedule;
pub mod seed;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod smtp;
pub mod space_periods;
pub mod space_rates;
pub mod sql;
pub mod support;
pub mod tabular;
pub mod tax_code;
pub mod templates;
pub mod tenancy;
pub mod testing;

pub use app::configure;
pub use routes::openapi;

use std::error::Error;
use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::error::AppError;

#[derive(Clone)]
pub struct AppState {
    /// Dominio sotto cui stanno i sottodomini degli enti (es. `localhost` in sviluppo).
    pub base_domain: Arc<str>,
    pub secure_cookies: bool,
    /// Provider di pagamento finto (sviluppo e test): mai in produzione.
    pub fake_payments: bool,
    /// Indirizzo dell'API di Stripe (`STRIPE_API_BASE`) al posto di quello vero: un finto, nei test.
    pub stripe_api_base: Option<Arc<str>>,
    /// Indirizzo dell'API di PayPal (`PAYPAL_API_BASE`) al posto di quelli veri: un finto, nei test.
    pub paypal_api_base: Option<Arc<str>>,
    pub master_key: crypto::MasterKey,
    /// Lettura dei record TXT per la verifica dei domini.
    pub dns: dns::Dns,
    /// Nome a cui puntano i CNAME dei domini propri (`DOMAIN_CNAME_TARGET`).
    pub cname_target: Option<Arc<str>>,
    /// Accesso con Google, Microsoft e il fornitore finto di sviluppo.
    pub sso: Arc<actions::sso::Sso>,
    /// Servizio PDF (`PDF_SERVICE_URL`); senza, le esportazioni in PDF rispondono non disponibili.
    pub pdf_service: Option<Arc<str>>,
    /// Segreto del webhook dei rimbalzi email (`EMAIL_WEBHOOK_SECRET`); senza, la rotta non c'è.
    pub email_webhook_secret: Option<Arc<str>>,
    /// I webhook in uscita verso indirizzi privati (`WEBHOOK_ALLOW_PRIVATE=1`): solo sviluppo e test.
    pub webhook_allow_private: bool,
    /// La verifica in due passaggi degli operatori della console (`OPERATOR_2FA`, predefinita
    /// attiva). Spenta, l'accesso chiede solo email e password; segreti e codici restano salvati.
    pub operator_two_factor: bool,
    /// Il bot Telegram della piattaforma (`TELEGRAM_BOT_TOKEN`), per gli enti senza un bot proprio.
    pub telegram_bot_token: Option<Arc<str>>,
    /// Indirizzo dell'API di Telegram (`TELEGRAM_API_BASE`) al posto di quello vero: un finto, nei test.
    pub telegram_api_base: Option<Arc<str>>,
    /// L'emittente Google Wallet della piattaforma (`GOOGLE_WALLET_ISSUER_ID`,
    /// `GOOGLE_WALLET_KEY_FILE`), per le entità senza un emittente proprio.
    pub google_wallet: Option<Arc<actions::google_wallet::Issuer>>,
    /// Indirizzo delle API di Google Wallet e del token (`GOOGLE_WALLET_API_BASE`) al posto di
    /// quelli veri: un finto, nei test.
    pub google_wallet_api_base: Option<Arc<str>>,
}

/// La `MASTER_KEY` di `.env.example`, pubblica: va bene solo in sviluppo (`SECURE_COOKIES=false`).
fn is_example_key(key: &str) -> bool {
    key.trim() == "c29sby1zdmlsdXBwby1tYWktaW4tcHJvZHV6aW9uZSE="
}

/// `OPERATOR_2FA`: `false` spegne la verifica in due passaggi della console. In produzione
/// (`APP_ENV=production`) serve anche `OPERATOR_2FA_ALLOW_DISABLED_IN_PRODUCTION=true`, se no il
/// server non parte.
pub fn operator_two_factor(get: impl Fn(&str) -> Option<String>) -> Result<bool, String> {
    let on = get("OPERATOR_2FA").is_none_or(|v| v.trim() != "false");
    let production = get("APP_ENV").is_some_and(|v| v.trim() == "production");
    let allowed =
        get("OPERATOR_2FA_ALLOW_DISABLED_IN_PRODUCTION").is_some_and(|v| v.trim() == "true");
    if !on && production && !allowed {
        return Err("OPERATOR_2FA=false in produzione: la console resterebbe protetta dalla sola \
                    password. Per farlo davvero aggiungere OPERATOR_2FA_ALLOW_DISABLED_IN_PRODUCTION=true"
            .into());
    }
    Ok(on)
}

fn validate_production(get: impl Fn(&str) -> Option<String>) -> Result<(), String> {
    if !get("APP_ENV").is_some_and(|v| v.trim().eq_ignore_ascii_case("production")) {
        return Ok(());
    }
    for (name, allowed) in [
        ("SECURE_COOKIES", "true"),
        ("APP_DEBUG", "false"),
        ("SSO_DEV", "false"),
        ("FAKE_PAYMENTS", "false"),
        ("WEBHOOK_ALLOW_PRIVATE", "0"),
    ] {
        if get(name).is_some_and(|v| {
            v.trim() != allowed && !(name == "WEBHOOK_ALLOW_PRIVATE" && v.trim() == "false")
        }) {
            return Err(format!("{name} non sicuro in produzione"));
        }
    }
    let key = get("MASTER_KEY").ok_or("MASTER_KEY mancante")?;
    if is_example_key(&key) {
        return Err("MASTER_KEY di esempio vietata in produzione".into());
    }
    crypto::MasterKey::from_base64(&key)?;
    if let (Some(db), Some(owner)) = (get("DATABASE_URL"), get("OWNER_DATABASE_URL")) {
        let app = reqwest::Url::parse(&db).map_err(|_| "DATABASE_URL non valido")?;
        let admin = reqwest::Url::parse(&owner).map_err(|_| "OWNER_DATABASE_URL non valido")?;
        if app.username() == admin.username()
            || (app.password().is_some() && app.password() == admin.password())
        {
            return Err("servono credenziali distinte per i ruoli del database".into());
        }
    }
    Ok(())
}

fn env(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("variabile d'ambiente {name} mancante"))
}

impl AppState {
    /// Lo stato dalle variabili d'ambiente. Il database è quello di Laravel (`DATABASE_URL`,
    /// `app_user`, RLS attiva); `app_owner` (`OWNER_DATABASE_URL`) è per le migrazioni.
    pub async fn from_env() -> Result<Self, Box<dyn Error + Send + Sync>> {
        let secure_cookies = env("SECURE_COOKIES").map(|v| v != "false").unwrap_or(true);
        if secure_cookies && env("MASTER_KEY").is_ok_and(|k| is_example_key(&k)) {
            return Err("MASTER_KEY è quella di .env.example: fuori dallo sviluppo serve una chiave propria \
                        (openssl rand -base64 32)"
                .into());
        }
        // l'avviso nei log e il blocco in produzione sono all'avvio (`app.rs`)
        let operator_two_factor = operator_two_factor(|name| env(name).ok())?;
        Ok(Self {
            operator_two_factor,
            base_domain: env("BASE_DOMAIN")?.into(),
            secure_cookies,
            master_key: crypto::MasterKey::from_env()?,
            dns: Arc::new(dns::SystemDns::new()?),
            cname_target: env("DOMAIN_CNAME_TARGET").ok().map(Into::into),
            pdf_service: env("PDF_SERVICE_URL").ok().map(Into::into),
            sso: Arc::new(actions::sso::Sso::from_env()),
            fake_payments: env("FAKE_PAYMENTS").is_ok_and(|v| v == "true"),
            stripe_api_base: env("STRIPE_API_BASE").ok().map(Into::into),
            paypal_api_base: env("PAYPAL_API_BASE").ok().map(Into::into),
            // vuoto vale non impostato: se no passerebbe chi non manda nessun segreto
            email_webhook_secret: env("EMAIL_WEBHOOK_SECRET")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(Into::into),
            webhook_allow_private: env("WEBHOOK_ALLOW_PRIVATE").is_ok_and(|v| v == "1"),
            telegram_bot_token: env("TELEGRAM_BOT_TOKEN")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(Into::into),
            telegram_api_base: env("TELEGRAM_API_BASE").ok().map(Into::into),
            google_wallet: actions::google_wallet::Issuer::from_env(),
            google_wallet_api_base: env("GOOGLE_WALLET_API_BASE").ok().map(Into::into),
        })
    }
}

/// Lo stato dell'API in un handler: `State(state): State<AppState>`, come in axum, ma preso dal
/// container di Laravel (registrato in `app.rs`, sostituito nei test).
pub struct State<T>(pub T);

impl<S: Send + Sync> FromRequestParts<S> for State<AppState> {
    type Rejection = AppError;

    async fn from_request_parts(_parts: &mut Parts, _state: &S) -> Result<Self, AppError> {
        let state = laravel::resolve::<AppState>()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(State(AppState::clone(&state)))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn produzione_senza_opzioni_di_sviluppo() {
        let check = |key: &str, val: &str| {
            super::validate_production(|name| match name {
                "APP_ENV" => Some("production".into()),
                n if n == key => Some(val.into()),
                "MASTER_KEY" => Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".into()),
                "DATABASE_URL" => Some("postgres://app:pw@db/db".into()),
                _ => None,
            })
        };
        assert!(check("SECURE_COOKIES", "true").is_ok());
        for (key, value) in [
            ("SECURE_COOKIES", "false"),
            ("SSO_DEV", "true"),
            ("FAKE_PAYMENTS", "true"),
            ("APP_DEBUG", "true"),
            ("WEBHOOK_ALLOW_PRIVATE", "1"),
            ("MASTER_KEY", "c29sby1zdmlsdXBwby1tYWktaW4tcHJvZHV6aW9uZSE="),
            ("OWNER_DATABASE_URL", "postgres://owner:pw@db/db"),
        ] {
            assert!(check(key, value).is_err(), "{key}");
        }
    }

    #[test]
    fn verifica_degli_operatori_da_variabile() {
        let with = |vars: &'static [(&'static str, &'static str)]| {
            super::operator_two_factor(move |n| {
                vars.iter()
                    .find(|(k, _)| *k == n)
                    .map(|(_, v)| (*v).to_owned())
            })
        };
        assert_eq!(with(&[]), Ok(true), "predefinita attiva");
        assert_eq!(with(&[("OPERATOR_2FA", "true")]), Ok(true));
        assert_eq!(with(&[("OPERATOR_2FA", "false")]), Ok(false));
        assert_eq!(
            with(&[("OPERATOR_2FA", "false"), ("APP_ENV", "local")]),
            Ok(false)
        );
        assert!(
            with(&[("OPERATOR_2FA", "false"), ("APP_ENV", "production")]).is_err(),
            "in produzione non parte"
        );
        assert_eq!(
            with(&[
                ("OPERATOR_2FA", "false"),
                ("APP_ENV", "production"),
                ("OPERATOR_2FA_ALLOW_DISABLED_IN_PRODUCTION", "true")
            ]),
            Ok(false)
        );
        assert_eq!(with(&[("APP_ENV", "production")]), Ok(true));
    }

    #[test]
    fn la_chiave_d_esempio_e_quella_di_env_example() {
        let key = include_str!("../.env.example")
            .lines()
            .find_map(|l| l.strip_prefix("MASTER_KEY="))
            .unwrap();
        assert!(super::is_example_key(key));
        assert!(!super::is_example_key(
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
        ));
    }
}
