#![recursion_limit = "256"]
pub mod access_recovery;
pub mod addons;
pub mod admissions;
pub mod affiliations;
pub mod api_v1;
mod app;
pub mod asset_files;
pub mod assignments;
pub mod auth;
pub mod backup;
pub mod bank;
pub mod bank_assign;
pub mod bank_files;
pub mod booking_flow;
pub mod booking_shares;
pub mod bookings;
pub mod branding;
pub mod cash;
pub mod charges;
pub mod checkin;
pub mod checks;
mod commands;
pub mod conditions;
pub mod config_api;
pub mod config_io;
pub mod consents;
pub mod console;
pub mod credit;
pub mod crypto;
pub mod custom_fields;
pub mod delivery;
pub mod dns;
pub mod document_files;
pub mod document_requests;
pub mod document_templates;
pub mod documents;
pub mod domains;
pub mod donations;
pub mod dunning;
pub mod emails;
pub mod enrollment_bulk;
pub mod enrollment_rules;
pub mod enrollment_summary;
pub mod enrollments;
pub mod error;
pub mod estimates;
pub mod events;
pub mod examples;
pub mod exports;
pub mod families;
pub mod files;
pub mod fiscal;
pub mod forms;
pub mod gdpr;
pub mod governance;
pub mod groups;
pub mod guard;
pub mod guardianships;
pub mod holidays;
pub mod home;
pub mod i18n;
pub mod imports;
pub mod inbound;
pub mod inventory;
pub mod invoices;
pub mod jobs;
pub mod languages;
pub mod layouts;
pub mod ledger;
pub mod levels;
pub mod lists;
pub mod loan_kits;
pub mod loan_requests;
pub mod loans;
pub mod mcp;
pub mod members;
pub mod membership;
pub mod membership_fees;
pub mod merge;
pub mod messages;
pub mod models;
pub mod modifications;
pub mod networks;
pub mod notes;
pub mod notifications;
pub mod oauth;
pub mod offer_types;
pub mod offers;
pub mod pagination;
pub mod passes;
pub mod passkeys;
pub mod payments;
pub mod pdf;
pub mod permissions;
pub mod person_io;
pub mod persons;
pub mod places;
pub mod portal;
pub mod practices;
pub mod price_lists;
pub mod price_rules;
pub mod prices;
pub mod profiles;
pub mod providers;
pub mod public_bookings;
pub mod receipts;
pub mod recoveries;
pub mod recovery;
pub mod register;
pub mod relations;
pub mod relationships;
pub mod roles;
pub mod routes;
pub mod safeguarding;
mod schedule;
pub mod section_revenue;
pub mod seed;
pub mod signatures;
pub mod signup;
pub mod smtp;
pub mod space_periods;
pub mod space_rates;
pub mod spaces;
pub mod sql;
pub mod sso;
pub mod staff;
pub mod staff_records;
pub mod stocktake;
pub mod stripe;
pub mod structure;
pub mod support;
pub mod suspensions;
pub mod tabular;
pub mod tax_code;
pub mod teaching;
pub mod template_texts;
pub mod templates;
pub mod tenancy;
pub mod terms;
pub mod testing;
pub mod transfers;
pub mod trash;
pub mod twofa;
pub mod waitlist;
pub mod webhooks;
pub mod widgets;

pub use app::configure;
pub use routes::{axum_app, openapi};

use std::error::Error;
use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

use crate::error::AppError;

#[derive(Clone)]
pub struct AppState {
    /// Connessioni come `app_user`: soggette alla RLS.
    pub pool: PgPool,
    /// Dominio sotto cui stanno i sottodomini degli enti (es. `localhost` in sviluppo).
    pub base_domain: Arc<str>,
    pub secure_cookies: bool,
    /// Provider di pagamento finto (sviluppo e test): mai in produzione.
    pub fake_payments: bool,
    /// Stripe Connect; senza chiavi è spento.
    pub stripe: Option<Arc<stripe::StripeConfig>>,
    pub master_key: crypto::MasterKey,
    /// Lettura dei record TXT per la verifica dei domini.
    pub dns: dns::Dns,
    /// Nome a cui puntano i CNAME dei domini propri (`DOMAIN_CNAME_TARGET`).
    pub cname_target: Option<Arc<str>>,
    /// Accesso con Google, Microsoft e il fornitore finto di sviluppo.
    pub sso: Arc<sso::Sso>,
    /// Servizio PDF (`PDF_SERVICE_URL`); senza, le esportazioni in PDF rispondono non disponibili.
    pub pdf_service: Option<Arc<str>>,
    /// L'API sta dietro un proxy che aggiunge l'IP del client in `X-Forwarded-For` (`TRUST_PROXY`).
    pub trust_proxy: bool,
}

fn env(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("variabile d'ambiente {name} mancante"))
}

impl AppState {
    /// Lo stato dalle variabili d'ambiente: si connette come app_user (`DATABASE_URL`, RLS attiva),
    /// come la connessione predefinita di Laravel. `app_owner` (`OWNER_DATABASE_URL`) è per le migrazioni.
    pub async fn from_env() -> Result<Self, Box<dyn Error + Send + Sync>> {
        let pool = PgPoolOptions::new()
            .max_connections(20)
            .connect_lazy(&env("DATABASE_URL")?)?;
        Ok(Self {
            pool,
            base_domain: env("BASE_DOMAIN")?.into(),
            secure_cookies: env("SECURE_COOKIES").map(|v| v != "false").unwrap_or(true),
            master_key: crypto::MasterKey::from_env()?,
            dns: Arc::new(dns::SystemDns::new()?),
            cname_target: env("DOMAIN_CNAME_TARGET").ok().map(Into::into),
            pdf_service: env("PDF_SERVICE_URL").ok().map(Into::into),
            sso: Arc::new(sso::Sso::from_env()),
            trust_proxy: env("TRUST_PROXY").is_ok_and(|v| v == "true"),
            fake_payments: env("FAKE_PAYMENTS").is_ok_and(|v| v == "true"),
            stripe: stripe::StripeConfig::from_env().map(Arc::new),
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
